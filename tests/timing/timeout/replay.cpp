#include <iostream>
#include "../sampled_sim.hpp"

static unsigned inputs(unsigned half) {
    unsigned n=half/256;
    if (n>=2 && n<80) return 1;
    if (n>=82 && n<400) return 1 | (255<<8);
    if (n>=410 && n<425) return 1 | (3<<8) | (n==414 ? 2 : 0);
    if (n>=430 && n<449) return 1 | (3<<8) | (n==433 ? 2 : 0);
    if (n<450) return 0;
    unsigned slot=n%8;
    return (slot < (n%16 < 8 ? 1u : 5u)) | ((slot==3) << 1) | (2u << 8);
}
int main(int argc,char **argv) try {
    if (argc!=4) return 2;
    unsigned status=0, due=0, accepted=0, expired=0, on_deadline=0, before_deadline=0;
    unsigned held=0, early_release=0, shortest=257, longest=0;
    auto step=[&](unsigned n,unsigned pins) {
        if (!status && (pins&1)) {
            unsigned delay=((pins>>8)&255)+1;
            due=n+delay; shortest=std::min(shortest,delay); longest=std::max(longest,delay);
            status=1; ++accepted;
        } else if (status==1) {
            early_release += !(pins&1);
            if (pins&2) {
                if (n==due) ++on_deadline;
                if (n<due) ++before_deadline;
                status=2;
            } else if (n==due) { status=6; ++expired; }
        } else if (status&2) {
            if (pins&1) ++held;
            else status=0;
        }
        return status<<24;
    };
    trace_sampled(argv[1],argv[3],128,1024,7u<<24,inputs,step);
    if (accepted<3 || !expired || !on_deadline || !before_deadline || !held || !early_release
        || shortest!=1 || longest!=256)
        throw std::runtime_error("missing timeout boundary coverage");
    std::ofstream out(argv[2]);
    out<<json({{"status","PASS"},{"kind","finite initialized official RTL simulation"},
        {"quantum_samples",1024},{"half_clocks",262144},{"accepted",accepted},{"timeout",expired},
        {"ready_on_deadline",on_deadline},{"ready_before_deadline",before_deadline},
        {"response_held",held},{"busy_after_request_release",early_release},
        {"shortest_deadline",shortest},{"longest_deadline",longest}}).dump(2)<<'\n';
    return out?0:1;
} catch (const std::exception &e) { std::cerr<<e.what()<<'\n'; return 1; }
