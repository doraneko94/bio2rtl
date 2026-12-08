#include <iostream>
#include <deque>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    VerilatedContext ctx;
    Sim sim(&ctx,100.0);
    sim.reset();
    auto& port=sim.ports.at("sfr");
    sim.apb_write(port,SFR.at("sfr_fifo_clr").offset,3);
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    auto levels=[&](){return sim.apb_read(port,SFR.at("sfr_flevel").offset)&255;};
    auto expect=[&](unsigned a,unsigned b){unsigned n=levels(); if(n!=(a|(b<<4)))
        throw std::runtime_error("FIFO level "+std::to_string(n)+" expected "+std::to_string(a|(b<<4)));};
    std::deque<uint32_t> pending;
    unsigned written=0,read=0;
    auto push=[&](){
        if((levels()&15)>=9) throw std::runtime_error("host offered data to a full FIFO");
        uint32_t word=written==0 ? 0xffffffffu : 0x91a53db7u*(written+1u);
        sim.apb_write(port,Sim::fifo_off(0,true),word);
        pending.push_back(word+1);++written;
    };
    auto pop=[&](){
        if(!(levels()>>4)) throw std::runtime_error("host read before output was available");
        uint32_t v=sim.apb_read(port,Sim::fifo_off(1,false));
        if(pending.empty() || v!=pending.front()) throw std::runtime_error("FIFO order/data at word "+std::to_string(read));
        pending.pop_front();++read;
    };
    expect(0,0);
    for(unsigned i=0;i<9;++i) sim.apb_write(port,Sim::fifo_off(0,true),0x11330000u+i);
    expect(9,0);
    execute_command(sim,{{"cmd","start"},{"cores",{0}}});
    // Core restart also clears the corresponding physical FIFO. Check this
    // on the public interface before submitting transactions for this run.
    sim.run_fclk_cycles(600); expect(0,0);
    for(unsigned i=0;i<9;++i) push();
    sim.run_fclk_cycles(600); expect(0,9);
    // A tenth result cannot be committed while the host withholds a pop.
    for(unsigned i=0;i<10;++i) push();
    sim.run_fclk_cycles(600); expect(9,9);
    sim.run_fclk_cycles(700); expect(9,9);
    for(unsigned i=0;i<19;++i) {pop();sim.run_fclk_cycles(95);}
    expect(0,0);
    sim.run_fclk_cycles(700);expect(0,0);
    for(unsigned group=0;group<16;++group) {
        for(unsigned i=0;i<8;++i) push();
        sim.run_fclk_cycles(500);
        for(unsigned i=0;i<8;++i) pop();
    }
    sim.run_fclk_cycles(200);expect(0,0);
    if(!pending.empty()) throw std::runtime_error("missing response");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"discarded_by_core_restart",9},{"written",written},{"read",read},
        {"full_levels",{9,9}},{"output_stall_clocks",700},{"empty_stall_clocks",700},
        {"scope","Finite public APB operations with official CPU x16/x17 and two physical FIFO banks"}}).dump(2)<<'\n';return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
