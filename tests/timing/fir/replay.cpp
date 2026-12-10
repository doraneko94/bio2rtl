#include "../sampled_sim.hpp"

int main(int argc,char **argv) try {
    if (argc!=4) return 2;
    auto input=[](unsigned half) {
        unsigned n=half/384;
        if(n<2) return 0u;
        if(n<12) return 0x180u;
        if(n<22) return 0x17fu;
        return (n*101+17u)%256u | ((n%7!=0)<<8) | ((n%19==0)<<9);
    };
    int last=0,older=0,result=0,minimum=0,maximum=0;
    unsigned clears=0,holds=0,updates=0;
    auto step=[&](unsigned, unsigned pins) {
        int sample=int(pins&255);
        if(sample>=128) sample-=256;
        if(pins&512) {last=older=result=0; clears+=bool(pins&256);}
        else if(pins&256) {
            result=sample+2*last+older;
            older=last; last=sample; ++updates;
            minimum=std::min(minimum,result); maximum=std::max(maximum,result);
        } else ++holds;
        return (uint32_t(result)&1023)<<16;
    };
    trace_sampled(argv[1],argv[3],192,512,0x03ff0000,input,step);
    if(minimum!=-512 || maximum!=508 || !clears || !holds) throw std::runtime_error("missing FIR coverage");
    std::ofstream out(argv[2]);
    out<<json({{"status","PASS"},{"samples",512},{"updates",updates},{"holds",holds},{"clear_with_valid",clears},
        {"minimum",minimum},{"maximum",maximum}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
