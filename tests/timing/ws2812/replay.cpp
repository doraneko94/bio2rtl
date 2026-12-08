#include "../sampled_sim.hpp"

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    constexpr unsigned period=131,samples=7600;
    unsigned elapsed=0,color=0,frames=0,zeros=0,ones=0;
    bool busy=false,done=false;
    auto input=[](unsigned half) {
        unsigned sample=half/(2*period), frame=sample/1900, relative=sample%1900;
        unsigned rgb=(frame*0x534627u+0xd26933u)&0xffffff;
        if(relative>100) rgb^=0xffffff;
        return (rgb<<8)|unsigned(relative>=5 && relative<1780);
    };
    auto step=[&](unsigned,unsigned p) {
        bool line=false;
        if(!busy) {
            if(done) done=p&1;
            else if(p&1) {busy=true;elapsed=0;color=p>>8;}
        } else {
            ++elapsed;
            if(elapsed>=808 && elapsed<880) {
                unsigned at=elapsed-808;
                bool bit=(color>>(23-at/3))&1;
                line=at%3==0 || (at%3==1 && bit);
                if(at%3==0) { if(bit) ++ones; else ++zeros; }
            }
            if(elapsed==1688) {done=true;busy=false;++frames;}
        }
        return (unsigned(line)<<1)|(unsigned(done)<<2);
    };
    trace_sampled(argv[1],argv[3],period,samples,6,input,step,350000000);
    if(frames!=4 || zeros+ones!=96 || !zeros || !ones) throw std::runtime_error("missing pixel data");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",samples},{"pixels",frames},
        {"zero_symbols",zeros},{"one_symbols",ones}}).dump(2)<<'\n';return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
