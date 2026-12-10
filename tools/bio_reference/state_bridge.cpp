// Checkpoint interface to the pinned upstream RTL. Input and output are observed at
// every half-clock after the official APB load/start sequence. The Rust checker
// chooses each input and checks the reachable transition relation.
#include "verilated_save.h"
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"
#include <iostream>
#include <unordered_map>
#include <algorithm>
#include "checkpoint_pages.hpp"
#define main upstream_cli_main
#include "bio_observed_driver.hpp"
#undef main
#include "cycle_boot.hpp"
#include "direct_cycle.hpp"

class Capture : public VerilatedSerialize {
public:
    std::string data;
    void flush() override {
        data.append(reinterpret_cast<const char*>(m_bufp), m_cp - m_bufp);
        m_cp = m_bufp;
    }
};

class Restore : public VerilatedDeserialize {
public:
    void rewind(const CheckpointPages& pages, const std::string& key, size_t length) {
        m_cp = m_bufp;
        m_endp = m_bufp + pages.restore(key, length, reinterpret_cast<char*>(m_bufp),
                                        bufferSize()-bufferInsertSize());
    }
    void fill() override {
        // The complete image is already resident. Check exact byte consumption
        // after deserialization. Verilator asks for a full chunk near EOF.
        if (m_cp >= m_endp) throw std::runtime_error("invalid checkpoint");
    }
    bool finished() const { return m_cp == m_endp; }
};

static void require_counter_hidden(Sim& sim, bool check_operand_capture, bool gpio_cycle) {
    // Pinned dual-port core: the only two consumers of clk_count are the x31
    // arms of the rdata muxes selected by the registered decoded_rs{1,2}.
    // Test both sides of every half-clock, regardless of read enable.
    auto* core = sim.dut->rootp->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    const bool ld_rs1 = core->__PVT__cpu_state == 0x20;
    const bool ld_rs2 = core->__PVT__cpu_state == 0x10;
    const bool rs1_is_count = core->__PVT__decoded_rs1 == 31;
    const bool rs2_is_count = core->__PVT__decoded_rs2 == 31;
    const bool trap = core->__PVT__instr_trap;
    const bool upper_or_jump = core->__PVT__is_lui_auipc_jal;
    const bool immediate = core->__PVT__is_jalr_addi_slti_sltiu_xori_ori_andi
                        || core->__PVT__is_slli_srli_srai;
    const bool hidden =
#include "counter_guard.inc"
    ;
    if (!hidden)
        throw std::runtime_error("UNSUPPORTED: core 0 clock counter selected");
}

int main(int argc, char** argv) try {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    const bool direct = argc == 9 && std::string(argv[4]) == "cycle-replay";
    const bool witness = (argc == 4 || argc == 5) && std::string(argv[2]) == "event-witness";
    const bool sample_replay = argc == 9 && std::string(argv[5]) == "sample-replay";
    const bool sampled = sample_replay || (argc == 6 && std::string(argv[5]) == "sample-batch");
    if (!direct && !sampled && (argc < 3 || argc > 5)) return 2;
    uint64_t exact_prefix = witness ? 0 : std::stoull(argv[2]);
    VerilatedContext ctx;
    const bool cold_batch = argc == 5 && std::string(argv[4]) == "cycle-batch";
    const bool batch = cold_batch || sampled;
    const bool cyclic = cold_batch || (argc == 5 && std::string(argv[4]) == "cycle");
    const bool pwm = argc == 5 && !cyclic;
    auto boot = [&](Sim& sim) {
        sim.reset();
        execute_command(sim, {{"cmd","load"},{"core",0},{"bin",argv[1]}});
        if (argc >= 4 && !(witness && std::string(argv[3]) == "default"))
            sim.apb_write(sim.ports.at("sfr"), SFR.at("sfr_sync_bypass").offset, std::stoul(argv[3]));
        if (pwm || sampled) {
            sim.apb_write(sim.ports.at("sfr"), SFR.at("sfr_qdiv0").offset, std::stoul(argv[4]));
            json config = {{"cmd","io_config"},{"snap_outputs",0}};
            if (sampled) config["snap_inputs"] = 0;
            execute_command(sim, config);
        }
        execute_command(sim, {{"cmd","start"},{"cores",{0}}});
        if (sim.dut->fclk) throw std::runtime_error("start did not finish on low fclk");
    };
    if (witness) {
        Sim s(&ctx, 1);
        boot(s);
        uint32_t external;
        size_t count, steps = 0;
        while (std::cin >> external) {
            if (!(std::cin >> count) || !count) return 2;
            for (size_t i = 0; i < count; ++i) {
                const auto oe = s.dut->gpio_dir;
                s.dut->gpio_in = (external & ~oe) | (s.dut->gpio_out & oe);
                s.half_step();
                std::cout << "WITNESS " << s.dut->gpio_dir << ' ' << s.dut->gpio_out << '\n';
                ++steps;
            }
        }
        std::cout << "REPLAY " << steps << std::endl;
        return std::cin.eof() && steps ? 0 : 2;
    }
    if (direct || sample_replay) {
        ctx.threads(1);
        if (sample_replay) direct_cycle(ctx, boot, argv[6], std::stoul(argv[7]), std::stoul(argv[8]), 0, true);
        else direct_cycle(ctx, boot, argv[5], std::stoul(argv[6]), std::stoul(argv[7]), std::stoull(argv[8]), false);
        return 0;
    }
    Sim sim(&ctx, 1);
    std::vector<HostDrive> waveform;
    uint32_t host_pos = 0;
    if (cyclic) {
        VerilatedContext recording;
        Sim recorder(&recording,1);
        recorder.before_half = [&](Sim& s) { waveform.push_back(host_at(s)); };
        boot(recorder);
        // The final bus lines stay idle until power-off. Keep address and
        // write data as driven by the upstream host at start completion.
        waveform.push_back(host_at(recorder));
        Verilated::threadContextp(&ctx);
        sim.dut->eval();
        std::cout << "BOOT " << waveform.size()-1 << std::endl;
    } else boot(sim);
    std::unordered_map<std::string, size_t> states;
    std::vector<const std::string*> keys;
    // Verilator serializes all four instruction memories at every half-clock.
    // Intern the exact lossless stream, including constant memories and FIFOs.
    CheckpointPages pages;
    Capture cap;
    Restore input;
    std::unordered_map<std::string,size_t> stopped;
    std::vector<bool> frozen;
    bool from_stopped = false;
    auto state_line = [&](size_t id, int read_pc) {
        std::cout << "STATE " << id << ' ' << sim.dut->gpio_dir << ' '
                  << sim.dut->gpio_out << ' ' << read_pc;
        if (sampled) std::cout << ' ' << (sim.dut->rootp->bio_bdma_wrapper__DOT__bio_bdma__DOT__penable & 1);
        std::cout << '\n';
        if (!batch) std::cout.flush();
    };
    auto emit = [&](int gpio_read_pc) {
        auto cone = cyclic && host_pos+1 == waveform.size() ? stopped_cone(sim) : std::string();
        if (from_stopped && cone.empty()) throw std::runtime_error("FAIL: stopped core invariant");
        if (!cone.empty()) {
            auto found=stopped.find(cone);
            if(found!=stopped.end()){
                state_line(found->second, -1);
                return;
            }
        }
        if (!exact_prefix) require_counter_hidden(sim, argc >= 5, cyclic || sampled);
        auto& count = sim.dut->rootp->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk_count[0];
        const auto original = count;
        if (!exact_prefix) count = 0;
        cap.data.clear();
        cap << *sim.dut;
        cap.flush();
        count = original;
        auto key = pages.encode(cap.data);
        key.append(reinterpret_cast<const char*>(&host_pos), sizeof(host_pos));
        key.push_back(static_cast<char>(sim.half_count % sim.pclk_div));
        key.append(reinterpret_cast<const char*>(&exact_prefix), sizeof(exact_prefix));
        auto [it, fresh] = states.emplace(std::move(key), keys.size());
        if (fresh) {keys.push_back(&it->first); frozen.push_back(!cone.empty());}
        if (!cone.empty()) stopped.emplace(std::move(cone),it->second);
        state_line(it->second, gpio_read_pc);
    };
    emit(-1);
    std::cout.flush();
    size_t from = 0, pending = 0;
    unsigned pin = 0, choice = 0;
    uint32_t external = 0;
    for (;;) {
        if (batch && !pending) {
            std::cout.flush();
            if (!(std::cin >> from >> pending >> pin)) break;
            if (!pending || pending > 256 || pin > 31) return 2;
        } else if (!batch && !(std::cin >> from >> external)) break;
        from_stopped = frozen.at(from);
        const auto& state = *keys.at(from);
        const auto phase_index = state.size() - sizeof(exact_prefix) - 1;
        std::memcpy(&host_pos, state.data()+phase_index-sizeof(host_pos), sizeof(host_pos));
        input.rewind(pages, state, phase_index-sizeof(host_pos));
        input >> *sim.dut;
        if (!input.finished()) throw std::runtime_error("incomplete restore");
        sim.half_count = static_cast<unsigned char>(state[phase_index]);
        std::memcpy(&exact_prefix, state.data()+phase_index+1, sizeof(exact_prefix));
        if (!exact_prefix) require_counter_hidden(sim, argc >= 5, cyclic || sampled);
        // Observe the two actual enabled register-file ports on an active
        // gated CPU clock. A decoded operand on a stalled clock is not a read.
        auto* core = sim.dut->rootp->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
        const auto& core_clocks = sim.dut->rootp->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk;
        const bool clk_was_low = !(core_clocks & 1);
        const bool gpio_read = (core->__Vcellinp__cpuregs__ren1 && core->__PVT__decoded_rs1 == 21)
                            || (core->__Vcellinp__cpuregs__ren2 && core->__PVT__decoded_rs2 == 21);
        const int pc = static_cast<int>(core->__PVT__reg_pc);
        unsigned reset = 0;
        const bool in_boot = cyclic && host_pos + 1 < waveform.size();
        if (batch) {
            external = uint32_t(choice & 1) << pin;
            reset = choice >> 1;
            if (++choice == (in_boot || sampled ? 2u : 4u)) {
                choice = 0;
                --pending;
                ++from;
            }
        } else if (cyclic && (!(std::cin >> reset) || reset > 1)) return 2;
        if (cyclic) {
            const auto& h = waveform.at(host_pos);
            drive_port(sim.ports.at("sfr"),h.sfr);
            drive_port(sim.ports.at("imem0"),h.imem);
            sim.dut->resetn = in_boot ? h.resetn : !reset;
        }
        sim.dut->gpio_in = (external & ~sim.dut->gpio_dir)
                         | (sim.dut->gpio_out & sim.dut->gpio_dir);
        if (cyclic || sampled) {
            const auto oe = sim.dut->gpio_dir;
            const auto data = sim.dut->gpio_out & oe;
            sim.dut->eval();
            if (sim.dut->gpio_dir != oe || (sim.dut->gpio_out & oe) != data)
                throw std::runtime_error("UNSUPPORTED: pad changed between clock edges");
            if (cyclic) {
                const auto& h = waveform.at(host_pos);
                if ((h.sfr.enable && h.sfr.sel && sim.dut->PREADY != h.sfr_ready)
                    || (h.imem.enable && h.imem.sel && sim.dut->IM0_PREADY != h.imem_ready))
                    throw std::runtime_error("UNSUPPORTED: boot handshakes depend on input");
            }
        }
        sim.half_step();
        if (cyclic || sampled) {
            // The only raw GPIO consumer is sync0 on posedge aclk (bio_bdma.sv
            // 869-881). After observing that edge the raw bus can be given its
            // canonical value. Both input choices are still explored on both phases.
            const auto oe = sim.dut->gpio_dir;
            const auto value = sim.dut->gpio_out & oe;
            sim.dut->gpio_in = 0;
            sim.dut->eval();
            if (sim.dut->gpio_dir != oe || (sim.dut->gpio_out & oe) != value)
                throw std::runtime_error("FAIL: raw GPIO changed a pad without a clock");
        }
        if (in_boot) ++host_pos;
        else if (exact_prefix) --exact_prefix;
        emit(clk_was_low && (core_clocks & 1) && gpio_read ? pc : -1);
    }
    return 0;
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
