#include <iostream>
#include <vector>
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main

struct Bus {
    static constexpr uint32_t scl=1u<<16,sda=1u<<17,pwm=1u<<24;
    Sim& sim;
    uint64_t half=0,rise=0,previous_rise=0;
    bool level=false,low=false;
    unsigned ack=0,nack=0,intervals=0;
    std::vector<unsigned> widths,periods;
    void advance(bool high,bool master_low,unsigned clocks,int required=-1) {
        low=master_low;
        for(unsigned i=0;i<2*clocks;++i) {
            uint32_t dir=sim.dut->gpio_dir, data=sim.dut->gpio_out;
            if((dir&~(sda|pwm)) || (dir&data&sda)) throw std::runtime_error("invalid pad ownership");
            bool pull=dir&sda;
            if(required>=0 && pull!=bool(required))
                throw std::runtime_error("ACK drive/release at interval "+std::to_string(intervals));
            sim.dut->gpio_in=(high?scl:0)|(!pull && !low?sda:0)|(dir&data&pwm);
            sim.half_step(); ++half;
            bool now=sim.dut->gpio_dir&sim.dut->gpio_out&pwm;
            if(now!=level) {
                if(now) {
                    previous_rise=rise;rise=half;
                    if(previous_rise) periods.push_back(rise-previous_rise);
                } else if(rise) widths.push_back(half-rise);
                level=now;
            }
        }
        ++intervals;
    }
    void start() {
        advance(false,low,100);advance(false,false,1900);advance(true,false,2000,0);advance(true,true,2000,0);
    }
    void stop() {
        advance(false,low,100);advance(false,true,1900);advance(true,true,2000,0);advance(true,false,2000,0);
    }
    void bit(bool pull,bool response) {
        advance(false,low,100);advance(false,pull,245);advance(false,pull,1655,response);advance(true,pull,2000,response);
    }
    void byte(unsigned b,bool accepted) {
        for(int i=7;i>=0;--i) bit(!(b&(1u<<i)),false);
        bit(false,accepted);
        if(accepted) ++ack; else ++nack;
    }
    void set(unsigned duty) {start();byte(0x84,true);byte(duty,true);stop();}
    void check_width(unsigned duty) {
        size_t before=widths.size();
        advance(true,false,4*65536,0);
        if(widths.size()<before+3) throw std::runtime_error("missing PWM periods");
        for(size_t i=widths.size()-3;i<widths.size();++i)
            if(widths[i]!=2*256*duty) throw std::runtime_error("PWM high half-clocks "+std::to_string(widths[i])+" duty "+std::to_string(duty));
    }
};
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    VerilatedContext ctx;
    Sim sim(&ctx,100.0);
    sim.dut->gpio_in=Bus::scl|Bus::sda;
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    execute_command(sim,{{"cmd","load"},{"core",1},{"bin",argv[3]}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_fifo_clr").offset,1);
    execute_command(sim,{{"cmd","fifo_event"},{"fifo",0},{"slot",0},{"level",0},{"greater_than",true}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv1").offset,256u<<16);
    if (!std::getenv("BIO2RTL_TEST_UNSNAPPED_PWM"))
        execute_command(sim,{{"cmd","io_config"},{"snap_outputs",1}});
    execute_command(sim,{{"cmd","start"},{"cores",{0,1}}});
    Bus b{sim};
    b.advance(true,false,4000,0);
    b.start(); b.byte(0x86,false); b.stop();
    b.set(64);b.check_width(64);
    b.start();b.byte(0x84,true);b.bit(true,false);b.bit(false,false);b.stop();
    b.check_width(64);
    b.start();b.byte(0x84,true);b.byte(192,true);b.start();b.byte(0x85,false);b.stop();
    b.check_width(192);
    b.set(255);b.check_width(255);
    b.set(1);b.check_width(1);
    for(auto p:b.periods) if(p!=2*65536u) throw std::runtime_error("unexpected period "+std::to_string(p));
    b.set(0); b.advance(true,false,2*65536);
    size_t pulses=b.widths.size(); b.advance(true,false,2*65536,0);
    if(b.level || pulses!=b.widths.size() || !(sim.dut->gpio_dir&Bus::pwm))
        throw std::runtime_error("zero duty did not hold");
    if((sim.apb_read(sim.ports.at("sfr"),SFR.at("sfr_flevel").offset)&15)!=0)
        throw std::runtime_error("pending duty transfer");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"scope","finite chip execution of two loaded BIO cores"},
        {"acks",b.ack},{"nacks",b.nack},{"wave_intervals",b.intervals},{"pwm_high_half_clocks",b.widths},
        {"period_half_clocks",b.periods},{"elapsed_half_clocks",b.half}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e){std::cerr<<e.what()<<'\n';return 1;}
