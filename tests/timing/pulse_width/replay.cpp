// Finite, pin-level conformance of the linked executable on pinned bio-sim.
// Only the phase of the first initialized Quantum is observed internally.
// Raw pin stimulus is a function of time, independent of the reference output.
#include <iostream>
#include <limits>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"

static uint32_t inputs(unsigned half) {
    unsigned slot = half / 512;
    bool level = (half >= 1203 && half < 137917) || (half >= 139521 && half < 147423);
    if (slot >= 300) level = ((half * 2654435761u) >> 31) != 0;
    unsigned select = (slot + half / 1439) & 3;
    bool clear = (half >= 143711 && half < 144325) || (slot >= 300 && slot % 41 == 13);
    return unsigned(level) | (select << 1) | (unsigned(clear) << 3);
}
int main(int argc, char **argv) try {
    if (argc != 4) return 2;
    constexpr uint32_t oe = 0xffu << 16;
    VerilatedContext ctx;
    Sim sim(&ctx, 1);
    sim.reset();
    execute_command(sim, {{"cmd","load"},{"core",0},{"bin",argv[1]}});
    sim.apb_write(sim.ports.at("sfr"), SFR.at("sfr_qdiv0").offset, 256u << 16);
    execute_command(sim, {{"cmd","io_config"},{"sync_bypass",0},{"snap_inputs",0},{"snap_outputs",0}});
    execute_command(sim, {{"cmd","start"},{"cores",{0}}});
    sim.run_fclk_cycles(1024);
    if (sim.dut->gpio_out || sim.dut->gpio_dir != oe) throw std::runtime_error("measurement boot failed");
    uint32_t sync1=0, sync2=0, count=0, last=0, staged=0, published=0;
    unsigned pulses=0, samples=0, reads_while_counting=0, selects=0, first=0, largest=0;
    auto *r=sim.dut->rootp;
    auto *c=r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    std::ifstream record(argv[3]);
    const json mapped=json::parse(record);
    for (unsigned half=0; half<512u*768; ++half) {
        const uint32_t raw=inputs(half);
        sim.dut->gpio_in=raw | (published & oe);
        bool rising=!sim.dut->fclk;
        if (rising) {
            const bool quantum=(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__penable & 1)!=0;
            if (quantum && !samples) {
                first=half;
                if (!(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1)
                    || c->__PVT__reg_pc!=mapped.at("wait_pc").get<unsigned>()
                    || c->__PVT__cpuregs__DOT__gpio_mask!=mapped.at("seed").at(18).get<uint32_t>()
                    || r->bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_in_sync0
                    || r->bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_in_sync1)
                    throw std::runtime_error("initialized Quantum boundary not reached");
                for (unsigned i : mapped.at("live"))
                    if (i>=1 && i<=15 && c->__PVT__cpuregs__DOT__regs[15-i]!=mapped.at("seed").at(i).get<uint32_t>())
                        throw std::runtime_error("initialized live word differs");
            }
            if (samples && quantum!=((half-first)%512==0)) throw std::runtime_error("nonperiodic sampling");
            if (quantum) {
                published=staged;
                if (sync2 & 8) count=last=0;
                else if (sync2 & 1) {
                    if (count!=std::numeric_limits<uint32_t>::max()) ++count;
                    if (last) { ++reads_while_counting; selects |= 1u<<((sync2>>1)&3); }
                } else if (count) { last=count; largest=std::max(largest,count); count=0; ++pulses; }
                staged=((last >> (8*((sync2>>1)&3))) & 255)<<16;
                ++samples;
            }
            sync2=sync1; sync1=raw;
        }
        sim.half_step();
        if (sim.dut->gpio_dir!=oe || (sim.dut->gpio_out & oe)!=published)
            throw std::runtime_error("pad mismatch at half-clock "+std::to_string(half));
    }
    if (samples!=768 || !pulses || !reads_while_counting || selects!=15 || largest<256)
        throw std::runtime_error("missing readout or carry witness");
    std::ofstream out(argv[2]);
    out << json({{"status","PASS"},{"kind","finite initialized official RTL simulation"},
        {"initialized_wait_and_live_words","PASS"},{"quantum_samples",samples},{"half_clocks",512u*768},{"nonzero_falls",pulses},
        {"sampled_period_fclk",256},{"max_completed_count",largest},
        {"reads_during_next_pulse",reads_while_counting},{"byte_selects_during_measurement",selects}}).dump(2) << '\n';
    return out ? 0 : 1;
} catch (const std::exception &e) { std::cerr << e.what() << '\n'; return 1; }
