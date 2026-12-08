// A single controller with pull-ups. Every driven and released SDA bit is
// checked from this endpoint's physical pins, independent of CPU state.
#include <iostream>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main

struct Bus {
    Sim& sim;
    static constexpr uint32_t SDA=1u<<17,SCL=1u<<16;
    uint32_t external=0x69c3;
    bool pull=false;
    unsigned checks=0,acks=0,nacks=0;
    bool target_low() const {return sim.dut->gpio_dir & SDA;}
    void advance(bool high, bool low, unsigned clocks, int required=-1) {
        pull=low;
        for(unsigned half=0;half<2*clocks;++half) {
            unsigned dir=sim.dut->gpio_dir, value=sim.dut->gpio_out;
            if((dir&SCL) || (dir&value&SDA)) throw std::runtime_error("non-open-drain bus");
            if(required>=0 && target_low()!=bool(required))
                throw std::runtime_error("SDA drive/release disagrees at observation "+std::to_string(checks));
            sim.dut->gpio_in=(external & ~dir & 65535) | (value & dir & 65535)
                | (high?SCL:0) | ((!low && !target_low())?SDA:0);
            sim.half_step();
        }
        ++checks;
    }
    void start() {
        advance(false,pull,100); advance(false,false,1900); advance(true,false,2000,0);
        advance(true,true,2000,0);
    }
    void stop() {
        advance(false,pull,100); advance(false,true,1900); advance(true,true,2000,0);
        advance(true,false,2000,0);
    }
    void bit(bool low,int drive) {
        advance(false,pull,100); advance(false,low,245);
        advance(false,low,1655,drive); advance(true,low,2000,drive);
    }
    void send(unsigned byte,bool ack=true) {
        for(int b=7;b>=0;--b) bit(!(byte&(1u<<b)),0);
        bit(false,ack);
        if(ack) ++acks; else ++nacks;
    }
    void read(unsigned expected,bool more) {
        for(int b=7;b>=0;--b) bit(false,!(expected&(1u<<b)));
        bit(more,0);
    }
    void select(unsigned reg) {start();send(0x84);send(reg);}
    void ports(unsigned dir,unsigned expected) {
        if((sim.dut->gpio_dir&65535)!=dir || ((sim.dut->gpio_out^expected)&dir))
            throw std::runtime_error("wide port direction/data");
    }
};
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    VerilatedContext ctx;
    Sim sim(&ctx,100.0);
    sim.dut->gpio_in=Bus::SCL|Bus::SDA|0x69c3;
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    execute_command(sim,{{"cmd","start"},{"cores",{0}}});
    Bus b{sim};
    b.advance(true,false,4000); b.ports(0,0);
    b.start(); b.send(0x86,false); b.stop();
    b.start(); b.send(0x84); b.send(6,false); b.stop();
    b.select(0); b.send(255); b.send(255); b.send(0xa5); b.send(0x5a); b.stop(); b.ports(65535,0x5aa5);
    b.select(2); b.start(); b.send(0x85); b.read(0xa5,true); b.read(0x5a,false); b.stop();
    b.select(0); b.send(0); b.send(0); b.stop(); b.ports(0,0);
    b.select(4); b.start(); b.send(0x85); b.read(0xc3,true); b.read(0x69,false); b.stop();
    b.select(4); b.send(1,false); b.stop();
    // Mixed input and output on both ports, then abandon a partial write.
    b.select(0); b.send(0x3c); b.send(0xc3); b.stop(); b.ports(0xc33c,0x5aa5);
    b.select(4); b.start(); b.send(0x85);
    const unsigned pins=(b.external & ~0xc33c) | (0x5aa5 & 0xc33c);
    b.read(pins & 255,true); b.read(pins >> 8,false); b.stop();
    b.select(2); b.bit(false,0); b.bit(true,0); b.bit(false,0); b.stop();
    b.select(2); b.start(); b.send(0x85); b.read(0xa5,true); b.read(0x5a,false); b.stop();
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"ack",b.acks},{"nack",b.nacks},
        {"waveform_intervals",b.checks},{"reference_hz",100000000},{"valid_by_clocks",345},
        {"scope","finite official RTL execution of the open-drain two-byte GPIO register protocol"}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
