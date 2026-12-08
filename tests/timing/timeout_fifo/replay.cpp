#include "../sampled_sim.hpp"
#include <deque>

static uint32_t wave(unsigned half) {
    unsigned n=half/1024, b=(n*73+23)&255, limit=3;
    bool shift=true,push=false,req=false;
    if(n<2) return 0;
    if(n<280) {req=n>=4 && n<275; limit=255;}
    else if(n<320) {push=true; req=n>=300 && n%2==0;}
    else if(n<360) req=(n%2)==0;
    else if(n<380) {req=n>=362 && n<=370; push=n==365;}
    else {
        unsigned r=n*1234567u;
        req=((r>>5)&3)<2; push=((r>>10)&7)<3; limit=(r>>16)&255;
    }
    return b|(unsigned(shift)<<8)|(unsigned(push)<<9)|(unsigned(req)<<10)|(limit<<11)|((n%4)<<19);
}
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    std::deque<uint32_t> words;
    uint32_t assembly=0,last=0;
    unsigned state=0,timer=0,accepted=0,popped=0,expired=0,blocked=0,swapped=0,wait_ticks=0,longest=0;
    auto step=[&](unsigned,unsigned p) {
        bool req=p&1024,was_full=words.size()==8,pop=false;
        if(p&256) assembly=(assembly<<8)|(p&255);
        if(state==1 || (!state && req)) {
            if(!words.empty()) {
                last=words.front(); words.pop_front(); state=2; timer=0; ++popped; pop=true;
                longest=std::max(longest,wait_ticks); wait_ticks=0;
            } else if(!state) {state=1; timer=(p>>11)&255; wait_ticks=0;}
            else {
                ++wait_ticks;
                if(timer) --timer;
                else {state=3; ++expired; longest=std::max(longest,wait_ticks); wait_ticks=0;}
            }
        } else if(state>=2 && !req) state=0;
        if(p&512) {
            if(words.size()<8) {words.push_back(assembly); ++accepted; swapped+=was_full && pop;}
            else ++blocked;
        }
        unsigned byte=(last>>(8*((p>>19)&3)))&255;
        return (byte<<24)|(unsigned(state==3)<<23)|(unsigned(state>=2)<<22)|(unsigned(words.size()==8)<<21);
    };
    trace_sampled(argv[1],argv[3],512,680,0xffe00000u,wave,step);
    if(!expired || !blocked || !swapped || longest!=256 || accepted-popped!=words.size())
        throw std::runtime_error("missing timeout/full queue coverage");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",680},{"writes",accepted},
        {"reads",popped},{"timeouts",expired},{"full_rejected",blocked},{"full_swap",swapped},
        {"longest_pending_samples",longest}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
