// Independent finite pad-level witness for the integration firmware.
// The input waveform depends only on elapsed time.
#include <iostream>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main
#include "Vbio_bdma_wrapper___024root.h"
int main(int argc, char **argv) try {
    if (argc != 4) return 2;
    constexpr unsigned period=256, samples=512, drive=0x1ff00;
    VerilatedContext ctx;
    Sim sim(&ctx,1);
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv0").offset,period<<16);
    execute_command(sim,{{"cmd","io_config"},{"sync_bypass",0},{"snap_inputs",0},{"snap_outputs",0}});
    execute_command(sim,{{"cmd","start"},{"cores",{0}}});
    auto *r=sim.dut->rootp;
    unsigned startup=0;
    while (!(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1) && startup++<512)
        sim.half_step();
    std::cerr<<"first wait after "<<startup<<" half cycles; data="<<sim.dut->gpio_out<<" enable="<<sim.dut->gpio_dir<<"\n";
    if (startup>=512 || sim.dut->gpio_out || sim.dut->gpio_dir!=0)
        throw std::runtime_error("initial wait, output or enables differ");
    unsigned sync1=0,sync2=0,old=0,phase=0,a=0,b=0,wrap_a=0,wrap_b=0,both=0,n=0;
    unsigned staged=0,published=0,enable=sim.dut->gpio_dir;
    for (unsigned half=0;half<2*period*samples;++half) {
        unsigned raw=unsigned(half/619 % 2) | unsigned(half/1277 % 2)<<1;
        sim.dut->gpio_in=raw | published;
        if (!sim.dut->fclk) {
            if (r->bio_bdma_wrapper__DOT__bio_bdma__DOT__penable & 1) {
                if (!(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1))
                    throw std::runtime_error("iteration missed its Quantum deadline");
                published=staged; enable=drive;
                unsigned falling=old & ~sync2;
                if (falling&1) { a=(a+1)%16; wrap_a+=a==0; }
                if (falling&2) { b=(b+1)%16; wrap_b+=b==0; }
                both+=falling==3;
                phase^=1; staged=(phase<<16)|(a<<8)|(b<<12);
                old=sync2; ++n;
            }
            sync2=sync1; sync1=raw;
        }
        sim.half_step();
        if (sim.dut->gpio_dir!=enable || (sim.dut->gpio_out&drive)!=published)
            throw std::runtime_error("pin mismatch at half clock "+std::to_string(half)+" expected="+std::to_string(published)+" observed="+std::to_string(sim.dut->gpio_out)+" enable="+std::to_string(sim.dut->gpio_dir));
    }
    if (n!=samples || !wrap_a || !wrap_b || !both) throw std::runtime_error("coverage missing");
    std::ofstream out(argv[2]);
    out << json({{"status","PASS"},{"method","finite simulation of official BIO RTL"},
                 {"quantum_ticks",n},{"fclk_hz",1000000},{"period_fclk",period},
                 {"half_clocks",2*period*samples},{"counter_wraps",{wrap_a,wrap_b}},
                 {"simultaneous_falls",both},{"observed_enable_mask",drive}}).dump(2) << '\n';
    return out ? 0 : 1;
} catch (const std::exception &e) { std::cerr << e.what() << '\n'; return 1; }
