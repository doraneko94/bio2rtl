// Finite reachability witnesses. Drive external inputs solely from elapsed time.
#pragma once
#include <iostream>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"

struct SampledPads { uint32_t data, oe; };

template<class Input, class Step>
void trace_sampled(const char *image, const char *manifest, unsigned period, unsigned samples,
                   uint32_t drive, Input input, Step step, unsigned reference_hz=1000000, uint32_t initial_pad=0, uint32_t idle_inputs=0, unsigned warmup_clocks=1024) {
    std::ifstream file(manifest);
    const json record=json::parse(file);
    VerilatedContext ctx;
    if (record.at("reference_clock_hz")!=reference_hz || record.at("period_clocks")!=period)
        throw std::runtime_error("compiled clock differs from external contract");
    Sim sim(&ctx,reference_hz / 1.0e6);
    sim.dut->gpio_in=idle_inputs;
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",image}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv0").offset,period<<16);
    execute_command(sim,{{"cmd","io_config"},{"sync_bypass",0},{"snap_inputs",0},{"snap_outputs",0}});
    execute_command(sim,{{"cmd","start"},{"cores",{0}}});
    sim.run_fclk_cycles(warmup_clocks);
    auto *r=sim.dut->rootp;
    auto *c=r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    unsigned first=0, observed=0;
    uint32_t sync1=idle_inputs, sync2=idle_inputs;
    SampledPads prepared{initial_pad,drive}, published=prepared;
    for (unsigned half=0; half<2*period*samples; ++half) {
        const uint32_t raw=(input(half) & ~published.oe) | (published.data & published.oe);
        sim.dut->gpio_in=raw;
        if (!sim.dut->fclk) {
            bool tick=(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__penable & 1)!=0;
            if (!observed && tick) {
                first=half;
                if (!(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1)
                    || c->__PVT__reg_pc!=record.at("wait_pc").get<unsigned>()
                    || c->__PVT__cpuregs__DOT__gpio_mask!=record.at("seed").at(18).get<uint32_t>()
                    || r->bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_in_sync0!=sync1
                    || r->bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_in_sync1!=sync2
                    || sim.dut->gpio_out!=initial_pad || sim.dut->gpio_dir!=drive)
                    throw std::runtime_error("initialized sampling boundary differs");
                for (unsigned i : record.at("live"))
                    if (i>=1 && i<=15 && c->__PVT__cpuregs__DOT__regs[15-i]!=record.at("seed").at(i).get<uint32_t>())
                        throw std::runtime_error("initialized live word differs");
            }
            if (observed && tick!=((half-first)%(2*period)==0))
                throw std::runtime_error("Quantum period differs");
            if (tick) {
                published=prepared;
                auto next=step(observed++,sync2);
                if constexpr (std::is_same_v<decltype(next),SampledPads>) prepared=next;
                else prepared={uint32_t(next),drive};
            }
            sync2=sync1; sync1=raw;
        }
        sim.half_step();
        if (sim.dut->gpio_dir!=published.oe || (sim.dut->gpio_out & published.oe)!=(published.data & published.oe))
            throw std::runtime_error("pad mismatch at half-clock "+std::to_string(half));
    }
    if (observed!=samples) throw std::runtime_error("incorrect sample count");
}
