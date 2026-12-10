// Sample the official pad ports, retaining changes in both data and direction.
static int trace_pins(Sim& sim,std::ifstream& stimulus,unsigned mhz) {
    uint32_t external;
    std::ofstream reads;
    if (const char *dest = std::getenv("BIO2RTL_OPERAND_TRACE")) {
        reads.open(dest);
        if (!reads) return 2;
        reads << "cycle pc rd rs1 rs2\n";
    }
    auto *core = sim.dut->rootp->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    const auto& clocks=sim.dut->rootp->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk;
    uint64_t cycle = 0;
    uint32_t old_oe = 0, old_out = 0;
    while (stimulus >> std::hex >> external) {
        for (unsigned step = 0; step < mhz; ++step) {
            for (int half = 0; half < 2; ++half) {
                const uint32_t oe = sim.dut->gpio_dir;
                sim.dut->gpio_in = (external & ~oe) | (sim.dut->gpio_out & oe);
                if (reads.is_open() && !(clocks & 1) && core->__Vcellinp__cpuregs__ren1) {
                    const unsigned pc = core->__PVT__reg_pc;
                    const unsigned rd = core->__PVT__decoded_rd, ra = core->__PVT__decoded_rs1, rb = core->__PVT__decoded_rs2;
                    sim.half_step();
                    if (clocks & 1) reads << cycle+1 << ' ' << pc << ' ' << rd << ' ' << ra << ' ' << rb << '\n';
                } else {
                    sim.half_step();
                }
            }
            ++cycle;
            const uint32_t oe = sim.dut->gpio_dir, out = sim.dut->gpio_out;
            if (cycle == 1 || oe != old_oe || out != old_out)
                printf("PAD %llu %08x %08x\n", (unsigned long long)cycle, oe, out);
            old_oe = oe;
            old_out = out;
        }
    }
    printf("SAMPLES %llu\n", (unsigned long long)cycle);
    return stimulus.eof() ? 0 : 2;
}
