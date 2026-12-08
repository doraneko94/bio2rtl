#include "../sampled_sim.hpp"

// A fixed master schedule, independent of the target's internal execution.
static uint32_t master(unsigned half) {
    unsigned tick=half/400, frame=tick/1300, slot=tick%1300;
    unsigned rx=(0x96u+frame*47)&255, tx=(0xb1u+frame*31)&255;
    bool pull=slot>=10 && slot<270;
    if(slot>=580 && slot<900) {
        unsigned i=slot-580;
        unsigned width=(frame%2 || (rx&(1u<<(i/40)))) ? 3 : 32;
        pull=i%40<width;
    }
    return (tx<<8) | (frame%2) | (unsigned(!pull)<<3);
}

int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    unsigned state=0,low=0,age=0,position=0,tx=0,rx=0,last=0,frames=0,presences=0,bits=0;
    bool direction=false,bit=false,done=false,pull=false;
    auto step=[&](unsigned tick,unsigned pins) {
        bool line=pins&8;
        unsigned frame=tick/1300, offset=tick%1300;
        if(frame%2 && offset>=580 && offset<900 && (offset-580)%40==6) {
            if(line!=bool(((0xb1u+frame*31)>>((offset-580)/40))&1))
                throw std::runtime_error("master sampled incorrect target bit");
            ++bits;
        }
        low=line ? 0 : std::min(240u,low+1);
        if(low==240) {state=1; age=position=0; pull=false;}
        else if(state==1 && line) {state=2;age=0;}
        else if(state==2) {
            if(++age==15) {pull=true;++presences;}
            if(age==75) {pull=false;state=5;age=0;}
        } else if(state==5 && line) state=3;
        else if(state==3 && !line) {
            state=4;age=0;
            if(!position) {direction=pins&1;tx=(pins>>8)&255;rx=0;}
            pull=direction && !(tx&1);
        } else if(state==4) {
            if(age<26) {++age;if(age==12) bit=line;if(age==22) pull=false;}
            else if(line) {
                rx=(rx>>1)|(unsigned(bit)<<7);tx>>=1;
                state=3;age=0;
                if(++position==8) {position=0;done=!done;++frames;
                    if(!direction) {
                        last=rx;
                        if(last!=((0x96u+frame*47)&255)) throw std::runtime_error("captured "+std::to_string(last)+" expected "+std::to_string((0x96u+frame*47)&255)+" at sample "+std::to_string(tick));
                    }
                }
            }
        }
        return SampledPads{(last<<24)|(unsigned(done)<<16),0xff010000u|(unsigned(pull)<<3)};
    };
    trace_sampled(argv[1],argv[3],200,5200,0xff010000,master,step,100000000,0,8);
    if(frames!=4 || presences!=4 || bits!=16) throw std::runtime_error("missing bus transactions");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",5200},{"presence",presences},
        {"frames",frames},{"sampled_tx_bits",bits}}).dump(2)<<'\n';return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
