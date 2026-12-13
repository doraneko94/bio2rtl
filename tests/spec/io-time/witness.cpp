// Independent expected words and pad stimuli from the frozen reference.
#include "../../timing/sampled_sim.hpp"

int main(int argc, char **argv) try {
    if (argc != 5 && argc != 6) return 2;
    std::ifstream sf(argv[2]), vf(argv[3]);
    const json record=json::parse(sf), vectors=json::parse(vf);
    const unsigned period=record.at("period_clocks"), hz=record.at("reference_clock_hz");
    const auto stimulus=vectors.at("input").get<std::vector<unsigned>>();
    const auto expected=vectors.at("data").get<std::vector<unsigned>>();
    const auto oe=record.at("initial_drive_mask").get<uint32_t>();
    const auto enables=vectors.value("oe",std::vector<unsigned>(stimulus.size(),oe));
    if (stimulus.empty() || stimulus.size()!=expected.size() || expected.size()!=enables.size()) return 2;
    unsigned count=unsigned(stimulus.size());
    auto pins=[&](unsigned half) {return stimulus.at(half/(2*period));};
    auto next=[&](unsigned n,unsigned sampled) {
        if ((sampled&255)!=stimulus.at(n))
            throw std::runtime_error("raw acquisition differs at sample "+std::to_string(n));
        return SampledPads{expected.at(n)<<16,enables.at(n)};
    };
    const unsigned warmup=argc==6 ? std::stoul(argv[5]) : 1024;
    trace_sampled(argv[1],argv[2],period,count,oe,pins,next,hz,record.at("seed").at(16).get<uint32_t>()&oe,0,warmup);
    std::ofstream out(argv[4]);
    out<<json({{"status","PASS"},{"initialized_boundary_witness","PASS"},{"samples",count},{"warmup_aclk",warmup},
        {"checked_half_clocks",2*period*count},{"period",period}}).dump(2)<<'\n';
    return out?0:1;
} catch(const std::exception &e) {std::cerr<<e.what()<<'\n';return 1;}
