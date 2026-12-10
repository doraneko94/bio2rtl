// A physical peer schedules changes from elapsed time alone.
#include "../sampled_sim.hpp"
constexpr unsigned period=193, samples=1800;
static uint32_t stimulus(unsigned half) {
    unsigned n=half/(period*2);
    if (n<4) return 0;
#if PULSE_WIDTH
    return unsigned(n<360 || (n%11<6 && n>362)) | ((n%4)<<1) | ((n%107==71 && n>400)<<3);
#elif VARIABLE_PWM
    if(n<680) return 511 | (100u<<9);
    if(n<1250) return 5 | (1023u<<9);
    return ((half/11)&15u) | (((half/13)&31u)<<9);
#else
    if(n<1200) return (1023u<<8) | (n<1100);
    return ((n%12)<7) | (((n%12)==5)<<1) | (3u<<8);
#endif
}
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    unsigned a=0,b=0,c=0,hit=0;
#if PULSE_WIDTH
    const unsigned drive=0xff0000;
    auto step=[&](unsigned, unsigned pins) {
        if(pins&8) a=b=0;
        else if(pins&1) { if(a!=UINT32_MAX) ++a; }
        else if(a) { b=a; a=0; }
        if(a && b>255) ++hit;
        return ((b>>(8*((pins>>1)&3)))&255)<<16;
    };
#elif VARIABLE_PWM
    const unsigned drive=1<<25;
    auto step=[&](unsigned, unsigned pins) {
        if(!a) {b=pins&511; c=(pins>>9)&1023;}
        unsigned value=(a<c)<<25;
        if(a==511) ++hit;
        a=a==b ? 0 : a+1;
        return value;
    };
#else
    const unsigned drive=7<<24;
    auto step=[&](unsigned n, unsigned pins) {
        if(!a && (pins&1)) { b=n+1+((pins>>8)&1023); a=1; }
        else if(a==1 && (pins&2)) a=2;
        else if(a==1 && n==b) {a=6; if(n>1000) ++hit;}
        else if((a&2) && !(pins&1)) a=0;
        return a<<24;
    };
#endif
    trace_sampled(argv[1],argv[3],period,samples,drive,stimulus,step,2000000);
    if(!hit) throw std::runtime_error("wide boundary was never reached");
    std::ofstream out(argv[2]); out<<json({{"status","PASS"},{"reference_hz",2000000},
        {"period_clocks",period},{"samples",samples},{"boundary_witnesses",hit}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
