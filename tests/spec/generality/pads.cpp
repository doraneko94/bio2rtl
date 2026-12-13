// Finite pin trace on the upstream four-core RTL. The reference shared object
// is compiled from the developer's C, independently of the extracted graph.
#include <dlfcn.h>
#include <iostream>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"

int main(int argc, char **argv) try {
    if (argc != 4) return 2;
    auto library = dlopen(argv[3], RTLD_NOW);
    if (!library) throw std::runtime_error(dlerror());
    auto step = reinterpret_cast<uint32_t (*)(uint32_t)>(dlsym(library, "reference_step"));
    auto mask = static_cast<const uint32_t *>(dlsym(library, "reference_mask"));
    auto stimulus = reinterpret_cast<uint32_t (*)(unsigned)>(dlsym(library, "external_stimulus"));
    const auto *sample_pc = static_cast<const unsigned *>(dlsym(library, "boot_probe_sample_pc"));
    if (!step || !mask || !*mask) throw std::runtime_error("missing C oracle");
    constexpr unsigned samples = 512;
    unsigned period = 256;
    if (const char *q = std::getenv("BIO_PROBE_QUANTUM")) {
        if (!sample_pc) throw std::runtime_error("alternate divider requires diagnostic observer");
        period = std::stoul(q);
        if (period < 2 || period > 65535) throw std::runtime_error("invalid divider");
    }
    VerilatedContext context;
    Sim sim(&context, 1);
    sim.reset();
    execute_command(sim, {{"cmd","load"},{"core",0},{"bin",argv[1]}});
    sim.apb_write(sim.ports.at("sfr"), SFR.at("sfr_qdiv0").offset, period << 16);
    execute_command(sim, {{"cmd","io_config"},{"sync_bypass",0},{"snap_inputs",0},{"snap_outputs",0}});
    execute_command(sim, {{"cmd","start"},{"cores",{0}}});
    auto *r = sim.dut->rootp;
    unsigned waited = 0;
    while (!(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1) && waited < 512) {
        sim.half_step();
        ++waited;
    }
    if (waited == 512 || sim.dut->gpio_dir || sim.dut->gpio_out)
        throw std::runtime_error("unexpected state before first sampled publication");

    uint32_t sync1=0, sync2=0, prepared=0, published=0, enabled=0;
    unsigned ticks=0, changes=0, sample_visits=0, actual_changes=0;
    uint32_t previous_output=sim.dut->gpio_out, previous_pc=~0u;
    auto *core=r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    json pc_trace=json::array();
    std::ofstream wait_trace;
    if (const char *path = std::getenv("BIO_WAIT_TRACE")) {
        wait_trace.open(path);
        if (!wait_trace) throw std::runtime_error("cannot open wait trace");
        wait_trace << "half,pc,decoded_rs2,halt,release,gpio_out,gpio_oe\n";
    }
    uint32_t last_pc=~0u, last_halt=~0u;
    bool last_core_clock=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk & 1;
    std::map<std::string, unsigned> fetch_windows, handshakes;
    unsigned pending_ready_on_fclk=0, retired_gpio_operand_edges=0;
    for (unsigned half=0; half < 2*period*samples; ++half) {
        // Includes long active-low selects, pulses and varying sample phase.
        uint32_t raw=((half/659)&1) | (((half/(half < 120000 ? 1093 : 509))&1)<<1) | (((half/17797)&1)<<2)
                     | (((half/20813)&1)<<3);
        if (stimulus) raw=stimulus(half);
        sim.dut->gpio_in = (raw & ~enabled) | (published & enabled);
        if (!sim.dut->fclk) {
            if (r->bio_bdma_wrapper__DOT__bio_bdma__DOT__penable & 1) {
                if (!sample_pc && !(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1))
                    throw std::runtime_error("missed Quantum at tick "+std::to_string(ticks));
                changes += published != prepared;
                published = prepared;
                enabled = *mask;
                prepared = step(sync2);
                ++ticks;
            }
            sync2=sync1;
            sync1=sim.dut->gpio_in;
        }
        const unsigned pc_before = core->__PVT__reg_pc, addr_before = core->mem_addr;
        const bool requested = core->mem_valid, ready = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__merged_mem_ready & 1;
        const bool dead = (r->bio_bdma_wrapper__DOT__bio_bdma__DOT__dead_cycle & 1) != 0;
        const bool read_gpio = (core->__Vcellinp__cpuregs__ren1 && core->__PVT__decoded_rs1==21)
            || (core->__Vcellinp__cpuregs__ren2 && core->__PVT__decoded_rs2==21);
        if (sample_pc && !sim.dut->fclk && requested && ready) ++pending_ready_on_fclk;
        sim.half_step();
        if (wait_trace.is_open()) {
            uint32_t pc=core->__PVT__reg_pc;
            unsigned halt=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1;
            unsigned release=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__penable & 1;
            if (pc!=last_pc || halt!=last_halt || release)
                wait_trace << half << ',' << pc << ',' << unsigned(core->__PVT__decoded_rs2) << ','
                           << halt << ',' << release << ',' << sim.dut->gpio_out << ',' << sim.dut->gpio_dir << '\n';
            last_pc=pc; last_halt=halt;
        }
        if (sample_pc) {
            bool clock=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk & 1;
            if (clock && !last_core_clock) {
                retired_gpio_operand_edges += read_gpio;
                if (requested) {
                    std::string request=std::to_string(pc_before)+"/"+std::to_string(addr_before)+"/"+
                        std::to_string(unsigned(ready))+"/"+std::to_string(unsigned(dead));
                    ++handshakes[request];
                }
                // Inputs just before the active edge are the ones consumed by the CPU.
                // The key below is explicitly the *post-edge* state of that interface.
                std::string key = std::to_string(core->__PVT__reg_pc) + "/" +
                    std::to_string(core->__PVT__cpu_state) + "/" + std::to_string(core->mem_addr) + "/" +
                    std::to_string(core->mem_valid) + "/" + std::to_string(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__merged_mem_ready & 1) + "/" +
                    std::to_string(core->trap);
                ++fetch_windows[key];
            }
            last_core_clock=clock;
            uint32_t pc=core->__PVT__reg_pc;
            if (pc!=previous_pc) {
                if (pc_trace.size()<64) pc_trace.push_back({{"half_clock",half},{"pc",pc},{"decoded_rs2",unsigned(core->__PVT__decoded_rs2)}});
                sample_visits += pc==*sample_pc;
                previous_pc=pc;
            }
            actual_changes += (sim.dut->gpio_out & *mask)!=(previous_output & *mask);
            previous_output=sim.dut->gpio_out;
            if (sim.dut->gpio_dir!=enabled) throw std::runtime_error("boot probe: unexpected pin direction");
            continue;
        }
        if (sim.dut->gpio_dir != enabled || (sim.dut->gpio_out & enabled) != published)
            throw std::runtime_error("pin mismatch at half-clock "+std::to_string(half)+
                " expected data/OE "+std::to_string(published)+"/"+std::to_string(enabled)+
                " observed "+std::to_string(sim.dut->gpio_out & enabled)+"/"+std::to_string(sim.dut->gpio_dir));
    }
    if (ticks != samples || !changes) throw std::runtime_error("missing samples or observable transitions");
    std::ofstream out(argv[2]);
    if (sample_pc) {
        out << json({{"status", sample_visits ? "REACHED" : "NOT_REACHED_IN_TRACE"},
            {"quantum_divider",period},{"requested_pre_core_edge_pc_address_ready_dead",handshakes},
            {"fclk_ready_valid_edges",pending_ready_on_fclk},{"gpio_operand_enabled_core_edges",retired_gpio_operand_edges},{"post_core_rising_edge_pc_state_addr_valid_ready_trap",fetch_windows},{"sample_pc",*sample_pc},{"visits",sample_visits},{"pc_transitions_prefix",pc_trace},
            {"quantum_releases",ticks},{"half_clocks",samples*2*period},{"actual_output_changes",actual_changes},
            {"reference_output_changes_from_initialized_recurrence",changes},
            {"scope","Fixed host start and independent input schedule on pinned RTL. Finite observation."}}).dump(2) << '\n';
        return out ? 0 : 1;
    }
    out << json({{"status","PASS"},{"reference_hz",1000000},{"quantum_clocks",period},
                 {"samples",ticks},{"half_clocks",samples*2*period},{"output_changes",changes},
                 {"drive_mask",*mask},{"scope","Finite official BIO RTL vs original C at pins"}}).dump(2) << '\n';
    return out ? 0 : 1;
} catch (const std::exception &e) { std::cerr << e.what() << '\n'; return 1; }
