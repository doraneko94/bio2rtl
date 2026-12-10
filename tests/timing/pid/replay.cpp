#include "../sampled_sim.hpp"

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    auto input=[](unsigned half) {
        unsigned n=half/512;
        if(n<2) return 0u;
        if(n<12) return 0x1807fu;
        if(n<22) return 0x17f80u;
        return ((n*101+17u)%256u) | (((n*53u)%256u)<<8) | ((n%7!=0)<<16) | ((n%19==0)<<17);
    };
    int prior=0,integral=0,outword=0;
    unsigned positive=0,negative=0,departures=0,conflicts=0,holds=0;
    auto signed_byte=[](unsigned raw){int v=int(raw&255); return v>=128 ? v-256 : v;};
    auto step=[&](unsigned, unsigned p) {
        if(p&(1<<17)) {prior=integral=outword=0; conflicts+=bool(p&(1<<16));}
        else if(p&(1<<16)) {
            int e=signed_byte(p)-signed_byte(p>>8), old=integral;
            integral=std::clamp(integral+e,-255,255);
            outword=2*e+integral+e-prior; prior=e;
            positive+=integral==255; negative+=integral==-255;
            departures+=std::abs(old)==255 && integral!=old;
        } else ++holds;
        return uint32_t(outword)<<20;
    };
    trace_sampled(argv[1],argv[3],256,512,0xfff00000,input,step);
    if(!positive || !negative || !departures || !conflicts || !holds) throw std::runtime_error("missing PID coverage");
    std::ofstream out(argv[2]);
    out<<json({{"status","PASS"},{"samples",512},{"upper",positive},{"lower",negative},
        {"leave_limit",departures},{"clear_with_valid",conflicts},{"holds",holds}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
