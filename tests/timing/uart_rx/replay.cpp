#include "../sampled_sim.hpp"

// A wall-clock transmitter sends back-to-back frames and a low stop bit.
// Its edge phase has no dependence on the reference core.
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    constexpr unsigned period=125, samples=2200;
    constexpr unsigned origin=6001, bit_halves=2000;
    auto input=[](unsigned half)->unsigned {
        if(half<1000) return 0;
        if(half<origin) return !(half>=2000 && half<2300); // false start
        unsigned index=(half-origin)/bit_halves, frame=index/10, bit=index%10;
        unsigned byte=(frame*73+0x39)&255;
        if(bit==0) return 0;
        if(bit==9) return frame%5!=3;
        return (byte>>(bit-1))&1;
    };
    unsigned n_good=0,n_bad=0,short_starts=0,last=0,byte=0,next=0;
    int bit=-2; // wait for idle; -1 means armed, 0 means sample the start
    auto step=[&](unsigned n, unsigned p) {
        bool v=p&1,good=false,bad=false;
        if(bit==-2) { if(v) bit=-1; }
        else if(bit==-1) { if(!v) {bit=0; next=n+4;} }
        else if(n==next) {
            next+=8;
            if(bit==0) {
                if(v) {bit=-1; ++short_starts;}
                else {bit=1;byte=0;}
            } else if(bit<=8) {byte|=unsigned(v)<<(bit-1); ++bit;}
            else if(v) {last=byte; good=true; bit=-1; ++n_good;}
            else {bad=true; bit=-2; ++n_bad;}
        }
        return (last<<16) | (unsigned(good)<<24) | (unsigned(bad)<<25);
    };
    trace_sampled(argv[1],argv[3],period,samples,0x3ff0000,input,step,1200000);
    if(!short_starts || n_good<4 || !n_bad) throw std::runtime_error("missing receive outcomes");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"good_frames",n_good},{"framing_errors",n_bad},
        {"rejected_starts",short_starts},{"samples",samples},{"reference_hz",1200000},{"bit_clocks",1000}}).dump(2)<<'\n';return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
