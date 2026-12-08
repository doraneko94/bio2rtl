#include "../sampled_sim.hpp"
#include <deque>

static uint32_t wave(unsigned half) {
    constexpr unsigned bit=8192, origin=16093;
    unsigned n=half/1024;
    bool rx=half>=4000;
    if(half>=7500 && half<9700) rx=false;
    if(half>=origin) {
        unsigned i=(half-origin)/bit, frame=i/10, k=i%10;
        unsigned byte=(frame*91+57)&255;
        rx=k==0 ? false : k==9 ? (n>=1800 || frame%7!=5) : (byte>>(k-1))&1;
    }
    bool push=n>=4 && (n<75 || n%31==5);
    bool pop=n>1100 && (n<1800 || n>=3000) && (n%4==1);
    return unsigned(rx)|(unsigned(push)<<1)|(unsigned(pop)<<2)|(((n*39+0xb5)&255)<<8);
}
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    std::deque<unsigned> tx,rx;
    unsigned tx_ticks=0,byte=0,next=0,rxbyte=0,last=0,line=1;
    unsigned rejected=0,transmitted=0,accepted=0,received=0,delivered=0,overruns=0,errors=0,shorts=0;
    int bit=-2; // wait for idle high, then wait for the start edge
    auto step=[&](unsigned n,unsigned p) {
        bool pushed=false,popped=false,overrun=false,bad=false;
        if(!tx_ticks && !tx.empty()) {
            byte=tx.front(); tx.pop_front(); tx_ticks=80; ++transmitted;
        }
        if(tx_ticks) {
            unsigned k=(80-tx_ticks)/8; --tx_ticks;
            line=k==0 ? 0 : k==9 ? 1 : (byte>>(k-1))&1;
        } else line=1;
        if(p&2) {
            if(tx.size()==8) ++rejected;
            else {tx.push_back((p>>8)&255); pushed=true; ++accepted;}
        }
        if((p&4) && !rx.empty()) {last=rx.front(); rx.pop_front(); popped=true; ++delivered;}
        bool pin=p&1;
        if(bit==-2) {if(pin) bit=-1;}
        else if(bit==-1) {if(!pin) {bit=0; next=n+4;}}
        else if(n==next) {
            next+=8;
            if(bit==0) {if(pin) {bit=-1; ++shorts;} else {bit=1;rxbyte=0;}}
            else if(bit<=8) {rxbyte|=unsigned(pin)<<(bit-1); ++bit;}
            else if(!pin) {bit=-2; bad=true; ++errors;}
            else {bit=-1; if(rx.size()==8) {overrun=true; ++overruns;} else {rx.push_back(rxbyte); ++received;}}
        }
        return (last<<16)|(line<<24)|(unsigned(tx.size()==8)<<25)|(unsigned(!rx.empty())<<26)|
            (unsigned(pushed)<<27)|(unsigned(popped)<<28)|(unsigned(overrun)<<29)|(unsigned(bad)<<30);
    };
    trace_sampled(argv[1],argv[3],512,3300,0x7fff0000,wave,step,4915200,1u<<24);
    std::cout<<"tx accepted "<<accepted<<" started "<<transmitted<<" rejected "<<rejected
        <<", rx stored "<<received<<" read "<<delivered<<" full "<<overruns
        <<" framing "<<errors<<" false start "<<shorts<<'\n';
    if(!rejected || !delivered || !overruns || !errors || !shorts ||
       accepted-transmitted!=tx.size() || received-delivered!=rx.size())
        throw std::runtime_error("missing concurrent transfer coverage");
    std::ofstream out(argv[2]);out<<json({{"status","PASS"},{"samples",3300},{"tx_enqueued",accepted},
        {"tx_frames_started",transmitted},{"tx_full_rejected",rejected},{"rx_enqueued",received},
        {"rx_dequeued",delivered},{"overrun",overruns},{"framing",errors},{"false_starts",shorts}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
