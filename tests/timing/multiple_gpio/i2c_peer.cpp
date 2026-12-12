// An external open-drain peer for the unmodified APB model. It drives only
// master pins; ACK, read data and output enable are observed on the bus.
#include <iostream>
#define main upstream_cli_main
#include "observe_driver.hpp"
#undef main

#include "i2c_peer.hpp"

int main(int argc,char **argv) try {
    if (argc!=5) return 2;
    unsigned mhz=std::stoul(argv[2]), rate=std::stoul(argv[3]);
    VerilatedContext ctx;
    Sim sim(&ctx,mhz);
    Bus<Sim> bus{sim,mhz*1000000,rate};
    sim.before_half=[&](Sim &){sim.dut->gpio_in=bus.resolved();};
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_config").offset,0);
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_sync_bypass").offset,0);
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv0").offset,1u<<16);
    execute_command(sim,{{"cmd","start"},{"cores",{0}},{"clkdiv_restart",true}});
    sim.run_fclk_cycles(4096);
    json result={{"reference_mhz",mhz},{"scl_hz",rate},{"boot_observation_clocks",4096},
        {"quantum_divider",1},{"snap",false},{"sync_bypass",0},{"hardware","NOT_TESTED"}};
    transactions(bus,result);
    std::ofstream(argv[4])<<result.dump(2)<<'\n';
    return 0;
} catch(const std::exception &e) { std::cerr<<e.what()<<'\n';return 1; }
