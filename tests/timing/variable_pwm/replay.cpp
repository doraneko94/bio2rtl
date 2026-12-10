// External configuration bus is generated solely from elapsed half clocks.
#include <iostream>
#include "../sampled_sim.hpp"

static unsigned config(unsigned half) {
    const unsigned epoch=half / 256;
    if (epoch < 2) return 0;
    if (epoch < 290) return 255 | ((epoch < 4 ? 128u : 17u) << 8);
    if (epoch < 540) return 4 | (511u << 8);
    if (epoch < 570) return 0;
    return ((half / 13) & 15u) | (((half / 17) & 31u) << 8);
}
int main(int argc,char **argv) try {
    if (argc!=4) return 2;
    unsigned phase=0,last=0,high=0,highs=0,lows=0;
    unsigned midchange=0,max_period=0,full=0,zero=0;
    auto step=[&](unsigned, unsigned pins) {
        unsigned period_field=pins & 255, high_field=(pins>>8) & 511;
        if (!phase) {
            last=period_field;
            high=high_field;
            max_period=std::max(max_period,last+1);
            full += high>last;
            zero += high==0;
        } else {
            midchange += last!=period_field || high!=high_field;
        }
        bool active=phase<high;
        if (active) ++highs;
        else ++lows;
        phase=phase==last ? 0 : phase+1;
        return unsigned(active)<<24;
    };
    trace_sampled(argv[1],argv[3],128,1024,1u<<24,config,step);
    if (!midchange || !highs || !lows || !zero || !full || max_period!=256)
        throw std::runtime_error("missing PWM boundary coverage");
    std::ofstream out(argv[2]);
    out<<json({{"status","PASS"},{"kind","finite initialized official RTL simulation"},
        {"quantum_samples",1024},{"half_clocks",256*1024},{"zero_percent_periods",zero},
        {"full_duty_periods",full},{"midperiod_config_changes_observed",midchange},{"longest_period",max_period}}).dump(2)<<'\n';
    return out?0:1;
} catch (const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
