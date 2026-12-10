// External producer, consumer and byte selector use only wall-clock time.
#include "../../timing/sampled_sim.hpp"
#include <deque>

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    constexpr unsigned period=512,samples=900;
    auto input=[](unsigned half) {
        unsigned n=half/(2*period), phase=n%80;
        if(n<5) return 0u;
        unsigned byte=(n*37+73)&255;
        unsigned pop=(phase<3 || (phase>=32 && phase<70));
        unsigned push=(phase>=6 && phase<50);
        return byte | ((n%4)<<8) | (1u<<10) | (push<<11) | (pop<<12);
    };
    std::deque<uint32_t> fifo;
    uint32_t staging=0,last=0;
    unsigned pushes=0,pops=0,blocked_push=0,blocked_pop=0,full_swap=0;
    auto step=[&](unsigned, unsigned p) {
        if(p&0x400) staging=(staging<<8)|(p&255);
        bool full=fifo.size()==8;
        bool pop=(p&0x1000) && !fifo.empty();
        if(pop) {last=fifo.front(); fifo.pop_front(); ++pops;}
        else if(p&0x1000) ++blocked_pop;
        bool push=(p&0x800) && fifo.size()<8;
        if(push) {fifo.push_back(staging); ++pushes;}
        else if(p&0x800) ++blocked_push;
        if(full && push && pop) ++full_swap;
        uint32_t byte=(last>>(8*((p>>8)&3)))&255;
        return (byte<<16) | (uint32_t(fifo.size())<<24) | (unsigned(pop)<<28) | (unsigned(push)<<29);
    };
    trace_sampled(argv[1],argv[3],period,samples,0x3fff0000,input,step);
    if(!full_swap || !blocked_pop || !blocked_push || pops<24 || pushes<24)
        throw std::runtime_error("FIFO coverage");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",samples},{"pushes",pushes},
        {"pops",pops},{"blocked_push",blocked_push},{"blocked_pop",blocked_pop},{"simultaneous_full",full_swap}}).dump(2)<<'\n';return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
