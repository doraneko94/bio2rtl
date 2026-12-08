#include "../sampled_sim.hpp"

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    constexpr unsigned period=192, samples=1200, cs=1<<26;
    unsigned edges=0, frames=0, tx=0, rx=0, last=0, distinct=0, old_byte=0;
    bool selected=false, clk=false, done=false;
    auto pins=[](unsigned half) {
        unsigned n=half/(period*2);
        unsigned start=n>=4 && n%31<22;
        return start | (((half/47)&1)<<1) | (((half/13)&255)<<8);
    };
    auto step=[&](unsigned,unsigned p) {
        if(!selected) {
            if(done) done=(p&1)!=0;
            else if(p&1) { selected=true; edges=rx=0; tx=(p>>8)&255; }
        } else if(edges==8 && !clk) {
            selected=false; done=true; last=rx; ++frames;
            distinct+=frames>1 && last!=old_byte; old_byte=last;
        } else if(!clk) clk=true;
        else { clk=false; rx=(rx<<1)|((p>>1)&1); ++edges; }
        unsigned pos=edges==8 ? 0 : 7-edges;
        return (last<<16) | (unsigned(clk)<<24) | (unsigned(selected && ((tx>>pos)&1))<<25)
            | (unsigned(!selected)<<26) | (unsigned(done)<<27);
    };
    trace_sampled(argv[1],argv[3],period,samples,0xfff0000,pins,step,1000000,cs);
    if(frames<2 || !distinct) throw std::runtime_error("insufficient completed distinct transfers");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",samples},{"frames",frames},
        {"changed_results",distinct},{"period_fclk",period}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) { std::cerr<<e.what()<<'\n';return 1; }
