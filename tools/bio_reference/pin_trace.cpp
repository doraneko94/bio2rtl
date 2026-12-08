#include <iostream>
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"

// Reuse upstream's clock, reset, loader, APB transactor and start sequence.
// The extra entry point samples the actual pad ports, including output enable.
#define main upstream_cli_main
#include "sim_main.cpp"
#undef main
#include "trace_pins.hpp"

int main(int argc, char** argv) {
    const bool initial_tail = argc == 6 && std::string(argv[4]) == "--initial-next-word";
    if (argc != 4 && !initial_tail) {
        std::cerr << "usage: bio-pin-trace firmware.bin stimulus.hex FCLK_MHZ [--initial-next-word HEX]\n";
        return 2;
    }
    std::ifstream stimulus(argv[2]);
    uint32_t external;
    if (!(stimulus >> std::hex >> external)) return 2;
    VerilatedContext ctx;
    const unsigned mhz = std::stoul(argv[3]);
    if (mhz == 0 || 500000 % mhz != 0) return 2;  // integral half-period in ps
    Sim sim(&ctx, mhz);  // Each external level is held for one microsecond.
    sim.dut->gpio_in = external;
    if (initial_tail) {
        std::ifstream firmware(argv[1], std::ios::ate | std::ios::binary);
        const std::streamoff bytes = firmware.tellg();
        if (bytes <= 0 || bytes % 4 || bytes >= 4096) return 2;
        size_t used = 0;
        const auto word = std::stoull(argv[5], &used, 16);
        if (used != std::string(argv[5]).size() || word > UINT32_MAX) return 2;
        // The official SIM memory's initial block assigns X to every word.
        // At time zero, after initial blocks and before the first clock, choose a
        // two-state valuation for just the first word the host will not load.
        sim.dut->eval();
        sim.dut->rootp->bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__imem__DOT__gen_RAM_SP_1024_32__DOT__m__DOT__mem[bytes/4] = word;
    }
    sim.reset();
    if (sim.apb_read(sim.ports.at("sfr"), SFR.at("sfr_cfginfo").offset) != CFGINFO_EXPECT)
        throw std::runtime_error("BIO cfginfo self-test failed");
    execute_command(sim, {{"cmd", "load"}, {"core", 0}, {"bin", argv[1]}});
    execute_command(sim, {{"cmd", "start"}, {"cores", {0}}});
    return trace_pins(sim,stimulus,mhz);
}
