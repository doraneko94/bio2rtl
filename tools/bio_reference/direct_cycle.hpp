// Finite cross-check of the host replay and state projections. This run drives
// the original APB transactor continuously, with no checkpoint/restore or state
// canonicalization. The unbounded structural product is checked separately.
#include <array>

template <class Boot>
static void direct_cycle(VerilatedContext& ctx, const Boot& boot, const char* reference, unsigned input,
                         unsigned output, size_t boot_edges, bool post_start_only) {
    if (input >= 32 || output >= 32) throw std::runtime_error("invalid GPIO number");
    struct Row { unsigned pad; std::array<size_t, 4> next; };
    std::ifstream file(reference);
    std::vector<Row> rows;
    Row row;
    while (file >> row.pad >> row.next[0] >> row.next[1] >> row.next[2] >> row.next[3])
        rows.push_back(row);
    if (rows.empty() || !file.eof()) throw std::runtime_error("invalid half-clock table");
    // Vary both the initial level and reset phase. Include long, short and
    // irregular pulses; let the running machine drive pads before later resets.
    constexpr unsigned traces = 12;
    const unsigned run_edges = post_start_only ? 16384 : 4096;
    for (unsigned trace = 0; trace < traces; ++trace) {
        Sim s(&ctx, 1);
        size_t edge = 0, state = 0;
        uint32_t random = 0x3212a75bu ^ trace;
        bool in_boot = true;
        auto check = [&]() {
            uint32_t oe = s.dut->gpio_dir;
            uint32_t mask = uint32_t(1) << output;
            unsigned pad = oe ? 2 + unsigned(bool(s.dut->gpio_out & mask)) : 0;
            if ((oe & ~mask) || pad != rows.at(state).pad)
                throw std::runtime_error("FAIL direct trace " + std::to_string(trace)
                    + " at half-clock " + std::to_string(edge));
        };
        s.dut->eval();
        if (post_start_only) boot(s);
        s.before_half = [&](Sim&) {
            check();
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            size_t elapsed = in_boot ? 0 : edge - boot_edges;
            unsigned gpio = trace % 3 == 0 ? unsigned(((edge + trace) / (post_start_only ? 5120 : 256)) & 1)
                : trace % 3 == 1 ? unsigned((edge + trace) & 1) : random & 1;
            bool reset = !post_start_only && !in_boot && (elapsed == 12 + trace || elapsed == 700 + trace ||
                (elapsed > 2800 && (random & 127) == 0));
            // Half the traces leave startup undisturbed until after the third full pulse.
            if ((trace & 1) && elapsed < 1900) reset = false;
            if (!in_boot) s.dut->resetn = !reset;
            uint32_t oe = s.dut->gpio_dir;
            s.dut->gpio_in = ((uint32_t(gpio) << input) & ~oe) | (s.dut->gpio_out & oe);
            s.dut->eval();
            check();
            state = rows.at(state).next[gpio + 2 * unsigned(reset)];
            ++edge;
        };
        if (!post_start_only) boot(s);
        if (edge != boot_edges) throw std::runtime_error("FAIL direct APB boot length");
        in_boot = false;
        for (unsigned i = 0; i < run_edges; ++i) s.half_step();
        check();
    }
    std::fflush(stdout);
    std::cout << "DIRECT PASS " << traces << " " << traces * (boot_edges + run_edges) << std::endl;
}
