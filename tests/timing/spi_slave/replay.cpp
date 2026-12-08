#include "../sampled_sim.hpp"

// One complete or aborted transfer per window, independent of either DUT.
static uint32_t wave(unsigned half) {
    unsigned slot=half/384, frame=slot/96, i=slot%96;
    unsigned byte=(frame*73+51)&255, clocks=(frame%4==2 ? 3 : 9);
    bool active=i>=5 && i<9+8*clocks;
    unsigned bit=i<9 ? 0 : (i-9)/8;
    unsigned sclk=active && i>=9 && (i-9)%8<4;
    // Change MOSI 2 samples before the rising edge, then hold through it.
    bit=i<7 ? 0 : (i-7)/8;
    return unsigned(!active) | (sclk<<1) | (((byte>>(7-bit%8))&1)<<2)
        | (((frame*53+119)&255)<<8);
}
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    unsigned count=0,tx=0,rx=0,last=0,bit=0,complete=0,abort=0;
    bool selected=false, previous=false;
    auto step=[&](unsigned,unsigned p) {
        bool clk=(p&2)!=0;
        if(p&1) {
            abort+=selected && count>0 && count<8;
            selected=false; count=0;
        } else if(!selected) {
            selected=true; tx=(p>>8)&255; count=bit=rx=0;
        } else if(count<8 && previous!=clk) {
            if(clk) { rx=(rx<<1)|((p>>2)&1); if(++count==8) { last=rx; ++complete; } }
            else ++bit;
        }
        previous=clk;
        bool miso=selected && bit<8 && ((tx>>(7-bit))&1);
        return SampledPads{(last<<16)|(unsigned(miso)<<24)|(unsigned(count==8)<<25),
                           0x02ff0000u|(unsigned(selected)<<24)};
    };
    trace_sampled(argv[1],argv[3],192,1600,0x02ff0000,wave,step,1000000,0,1);
    if(!abort || complete<2) throw std::runtime_error("missing aborted or completed frame");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",1600},{"frames",complete},
        {"aborted_frames",abort},{"period_fclk",192}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
