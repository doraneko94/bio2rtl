#include "../sampled_sim.hpp"

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    constexpr unsigned period=200, samples=5400;
    unsigned left=0,command=0,completed[4]={},reads=0,presence=0;
    bool done=false,result=false;
    auto input=[](unsigned half) {
        unsigned tick=half/(2*period), frame=tick/600, slot=tick%600, cmd=frame%4;
        // The external peripheral can be absent, or hold DQ low during its
        // read/presence interval. It uses only this controller's public schedule.
        bool req=slot>=5 && slot<560;
        bool low=(cmd==0 && (frame&4) && slot>=280 && slot<320)
              || (cmd==3 && (frame&4) && slot>=10 && slot<30);
        return unsigned(req) | (cmd<<1) | (unsigned(!low)<<3);
    };
    auto step=[&](unsigned,unsigned p) {
        if(left) {
            unsigned length=command ? 35 : 500, elapsed=length-left+1;
            if(command==3 && elapsed==7) { result=bool(p&8); reads|=1u<<result; }
            if(!command && elapsed==286) { result=!(p&8); presence|=1u<<result; }
            if(!--left) { done=true; ++completed[command]; }
        } else if(done) done=p&1;
        else if(p&1) { command=(p>>1)&3; left=command ? 35 : 500; }
        unsigned length=command ? 35 : 500, low=command==0 ? 250 : command==1 ? 32 : 3;
        bool pull=left && length-left<low;
        return SampledPads{(unsigned(done)<<16)|(unsigned(result)<<17),0x30000u|(unsigned(pull)<<3)};
    };
    trace_sampled(argv[1],argv[3],period,samples,0x30000,input,step,100000000,0,8);
    for(auto n:completed) if(!n) throw std::runtime_error("missing slot type");
    if(reads!=3 || presence!=3) throw std::runtime_error("missing read/presence outcome");
    std::ofstream out(argv[2]); out<<json({{"status","PASS"},{"samples",samples},
        {"slots_by_command",completed},{"presence_outcomes",2},{"read_outcomes",2}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
