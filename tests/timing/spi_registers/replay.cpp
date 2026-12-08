#include "../sampled_sim.hpp"
#include <array>

static uint32_t wave(unsigned half) {
    unsigned slot=half/512, frame=slot/168, t=slot%168;
    unsigned group=frame%16, addr=frame%4;
    unsigned cmd=addr|(group<4 || group>=12 ? 128 : 0)|(group>=8 && group<12 ? 4 : 0);
    unsigned payload=(0xa7+frame*41)&255, msg=cmd*256+payload;
    unsigned clocks=group>=12 ? 11 : 17;
    bool active=t>=5 && t<9+8*clocks;
    bool clk=active && t>=9 && (t-9)%8<4;
    unsigned bit=t<7 ? 0 : (t-7)/8;
    return unsigned(!active)|(unsigned(clk)<<1)|(((msg>>(15-bit%16))&1)<<2);
}
int main(int argc,char **argv) try {
    if(argc!=4) return 2;
    std::array<unsigned,4> words{},writes{},reads{};
    unsigned bits=0,request=0,reply=0,data=0,bad=0,aborts=0;
    bool selected=false,prev=false;
    auto step=[&](unsigned,unsigned p) {
        bool clk=p&2;
        if(p&1) {aborts+=selected && bits>0 && bits<16; selected=false; bits=reply=0;}
        else if(!selected) {selected=true; bits=request=reply=data=0;}
        else if(bits<16 && clk!=prev) {
            if(clk) {
                data=(data*2+((p>>2)&1))&255;
                if(++bits==8) request=data;
                if(bits==16) {
                    if((request&252)==128) {words[request&3]=data; ++writes[request&3];}
                    else if(request<4) ++reads[request];
                    else ++bad;
                }
            } else if(bits==8) reply=request<4 ? words[request] : 0;
            else reply=(reply*2)&255;
        }
        prev=clk;
        return SampledPads{(reply>>7)<<24,unsigned(selected)<<24};
    };
    trace_sampled(argv[1],argv[3],256,16*168,0,wave,step,1000000,0,1);
    for(unsigned i=0;i<4;++i)
        if(!writes[i] || !reads[i] || words[i]!=((0xa7+41*i)&255))
            throw std::runtime_error("missing or corrupt address "+std::to_string(i));
    if(bad!=4 || aborts!=4) throw std::runtime_error("missing rejected frames");
    std::ofstream out(argv[2]);
    out<<json({{"status","PASS"},{"writes",writes},{"reads",reads},{"invalid",bad},
        {"aborted",aborts},{"contents",words}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
