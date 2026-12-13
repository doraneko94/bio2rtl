// Observe an autonomous image from host start on the pinned official core.
#include <iostream>
#include <map>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main

int main(int argc, char **argv) try {
    if (argc < 3) return 2;
    // sampled_replay.sh passes the reference file as argument three.
    // A direct diagnostic rerun can supply an integer Quantum as argument four.
    const auto quantum = argc > 4 ? std::stoul(argv[4]) : 256ul;
    if (!quantum || quantum > 65535) throw std::runtime_error("invalid Quantum divider");
    VerilatedContext context;
    Sim sim(&context, 1);
    sim.reset();
    execute_command(sim, {{"cmd", "load"}, {"core", 0}, {"bin", argv[1]}});
    sim.apb_write(sim.ports.at("sfr"), SFR.at("sfr_qdiv0").offset, quantum << 16);
    execute_command(sim, {{"cmd","io_config"},{"sync_bypass",0},{"snap_inputs",0},{"snap_outputs",0}});
    execute_command(sim, {{"cmd", "start"}, {"cores", {0}}});
    sim.dut->gpio_in = 0;
    unsigned data = sim.dut->gpio_out, oe = sim.dut->gpio_dir, previous = 0, transitions = 0;
    json prefix = json::array();
    std::map<std::string, unsigned> intervals;
    constexpr unsigned halves = 262144;
    for (unsigned half = 1; half <= halves; ++half) {
        sim.half_step();
        unsigned next = sim.dut->gpio_out, next_oe = sim.dut->gpio_dir;
        if (data == next && oe == next_oe) continue;
        if (prefix.size() < 32) prefix.push_back({{"half",half},{"data",next},{"oe",next_oe}});
        // Measure settling intervals between externally visible transitions only.
        if (transitions) ++intervals[std::to_string(data & oe) + "/" + std::to_string(half - previous)];
        previous = half;
        ++transitions;
        data = next;
        oe = next_oe;
    }
    std::ofstream out(argv[2]);
    out << json({{"scope","Finite official RTL pin observation with zero external inputs after host start"},
                 {"half_clocks",halves},{"quantum_divider",quantum},{"transitions",transitions},
                 {"prefix",prefix},{"data_and_half_period_counts",intervals}}).dump(2) << '\n';
    return out ? 0 : 1;
} catch (const std::exception &e) {
    std::cerr << e.what() << '\n';
    return 1;
}
