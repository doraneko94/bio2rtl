// Select an allowed digital power-on valuation before the first evaluation.
// After construction only the unmodified upstream APB and clock driver runs.
#include <iostream>
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"
#define main upstream_cli_main
#include "park_driver.hpp"
#undef main
#include "../trace_pins.hpp"

int main(int argc, char **argv) {
    const bool prepare=argc==6 && std::string(argv[3])=="--prepare";
    if (argc!=3 && !prepare) return 2;
    const bool active = std::string(argv[2]) == "pending";
    const bool seeded_mask=active || std::string(argv[2])=="quiet";
    if (!seeded_mask && std::string(argv[2]) != "default") return 2;
    VerilatedContext ctx;
    Sim s(&ctx, 1);
    auto *c=s.dut->rootp->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__1__KET____DOT__core;
    if (seeded_mask) c->__PVT__cpuregs__DOT__gpio_mask=0xffffffff;
    if (active) {
        c->__PVT__cpu_state=0x40;
        c->__PVT__latched_rd=24;
        c->__PVT__latched_store=1;
        c->__PVT__latched_stalu=0;
        c->__PVT__latched_branch=0;
        c->__PVT__reg_out=4;
    }
    std::ifstream stimulus;
    if (prepare) {
        stimulus.open(argv[5]);
        uint32_t input;
        if (!(stimulus >> std::hex >> input)) return 2;
        s.dut->gpio_in=input;
    }
    unsigned previous_clocks=0, previous_reset_n=0, previous_en=0, previous_fclk=0;
    std::array<unsigned,4> reset_edges{}, advances{}, gaps{};
    if (prepare) {
        auto *r=s.dut->rootp;
        s.before_half=[&, r](Sim&){
            previous_fclk=s.dut->fclk;
            previous_en=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__en_sync;
            previous_clocks=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk;
#define CORE_RESET(n) (unsigned(r->bio_bdma_wrapper__DOT__bio_bdma__DOT____Vcellinp__mach__BRA__##n##__KET____DOT__core__resetn)<<n)
            previous_reset_n=CORE_RESET(0)|CORE_RESET(1)|CORE_RESET(2)|CORE_RESET(3);
#undef CORE_RESET
        };
        s.after_half=[&, r](Sim&){
            const auto rise=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk & ~previous_clocks;
            for (unsigned i=0;i<4;++i) {
                if ((rise>>i)&1) {
                    if ((previous_reset_n>>i)&1) ++advances[i];
                    else { ++reset_edges[i]; advances[i]=0; gaps[i]=0; }
                } else if (!previous_fclk && s.dut->fclk && ((previous_en & previous_reset_n)>>i & 1)) {
                    ++gaps[i];
                }
            }
        };
    }
    s.reset();
    if (prepare) {
        for (int i=0; i<4; ++i)
            execute_command(s, {{"cmd","load"},{"core",i},{"bin",argv[4]}});
        execute_command(s, {{"cmd","start"},{"cores",{0,1,2,3}}});
        s.run_fclk_cycles(256);
        execute_command(s, {{"cmd","start"},{"cores",json::array()}});
        s.run_fclk_cycles(64);
        for(unsigned i=0;i<4;++i)
            std::cout << "CLOCKS " << i << ' ' << reset_edges[i] << ' ' << advances[i] << ' ' << gaps[i] << '\n';
        s.before_half={}; s.after_half={};
        std::cout << "PARK " << uint32_t(s.dut->gpio_dir) << ' ' << uint32_t(s.dut->gpio_out) << '\n';
    }
    execute_command(s, {{"cmd","load"},{"core",0},{"bin",argv[1]}});
    execute_command(s, {{"cmd","start"},{"cores",{0}}});
    if (prepare) return trace_pins(s,stimulus,1);
    s.run_fclk_cycles(1024);
    std::cout << "OBS " << unsigned(c->__PVT__cpu_state) << ' '
              << unsigned(c->__PVT__latched_rd) << ' ' << std::hex
              << uint32_t(s.dut->gpio_dir) << ' ' << uint32_t(s.dut->gpio_out) << '\n';
    return 0;
}
