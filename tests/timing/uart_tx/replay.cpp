#include "../sampled_sim.hpp"

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    constexpr unsigned period=1000, samples=600;
    unsigned next_bit=0,tx=0,frames=0,seen=0;
    bool line=true,done=false;
    auto input=[](unsigned half) {
        unsigned tick=half/(2*period);
        return unsigned(tick>=4 && tick%24<18) | (((half/211)&255)<<8);
    };
    auto step=[&](unsigned, unsigned p) {
        if(next_bit==0) {
            if(done) done=p&1;
            else if(p&1) {tx=(p>>8)&255; next_bit=1; line=false;}
        } else if(next_bit<=8) {line=(tx>>(next_bit-1))&1; ++next_bit; seen|=1u<<line;}
        else if(next_bit==9) {line=true; ++next_bit;}
        else {done=true; ++frames; next_bit=0;}
        return (unsigned(line)<<16) | (unsigned(done)<<17);
    };
    trace_sampled(argv[1],argv[3],period,samples,0x30000,input,step,1200000,0x10000);
    if(frames<5 || seen!=3) throw std::runtime_error("missing UART serial values or frames");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"frames",frames},{"samples",samples},
        {"reference_hz",1200000},{"bit_clocks",1000}}).dump(2)<<'\n';return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
