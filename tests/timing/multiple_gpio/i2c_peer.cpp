// An external open-drain peer for the unmodified APB model. It drives only
// master pins; ACK, read data and output enable are observed on the bus.
#include <iostream>
#define main upstream_cli_main
#include "observe_driver.hpp"
#undef main

#include "i2c_peer.hpp"
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"
#include <deque>

int main(int argc,char **argv) try {
    if (argc<5 || argc>7) return 2;
    unsigned divider=argc>5 ? std::stoul(argv[5]) : 1;
    unsigned phase=argc>6 ? std::stoul(argv[6]) : 0;
    if (!divider || divider>65535) return 2;
    unsigned mhz=std::stoul(argv[2]), rate=std::stoul(argv[3]);
    VerilatedContext ctx;
    Sim sim(&ctx,mhz);
    Bus<Sim> bus{sim,mhz*1000000,rate};
    sim.before_half=[&](Sim &){sim.dut->gpio_in=bus.resolved();};
    auto *cpu=sim.dut->rootp->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    std::deque<std::pair<unsigned,unsigned>> pcs;
    unsigned clocks=0;
    sim.after_half=[&](Sim &){
        if(!sim.dut->fclk) return;
        ++clocks;
        unsigned pc=cpu->__PVT__reg_pc;
        if(pcs.empty() || pcs.back().second!=pc) {
            if(pcs.size()==48) pcs.pop_front();
            pcs.emplace_back(clocks,pc);
        }
    };
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_config").offset,0);
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_sync_bypass").offset,0);
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv0").offset,divider<<16);
    execute_command(sim,{{"cmd","start"},{"cores",{0}},{"clkdiv_restart",true}});
    sim.run_fclk_cycles(4096+phase);
    const unsigned origin=clocks;
    json result={{"reference_mhz",mhz},{"scl_hz",rate},{"boot_observation_clocks",4096+phase},
        {"quantum_divider",divider},{"snap",false},{"sync_bypass",0},{"hardware","NOT_TESTED"}};
    transactions(bus,result);
    if (result["status"]=="MISMATCH") {
        result["witness"]["last_pc_transitions_aclk_since_peer_start"]=json::array();
        for(auto [edge,pc]:pcs) result["witness"]["last_pc_transitions_aclk_since_peer_start"].push_back({int64_t(edge)-origin,pc});
        result["witness"]["pc_at_sample"]=cpu->__PVT__reg_pc;
    }
    std::ofstream(argv[4])<<result.dump(2)<<'\n';
    return 0;
} catch(const std::exception &e) { std::cerr<<e.what()<<'\n';return 1; }
