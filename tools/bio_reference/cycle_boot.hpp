// Record the ports driven by upstream reset/load/start, before each half edge.
struct ApbDrive {
    uint32_t addr, value;
    uint8_t strb, prot, sel, enable, write, active;
};
struct HostDrive {
    uint8_t resetn;
    ApbDrive sfr, imem;
    uint8_t sfr_ready, imem_ready;
};
#define READ_PORT(d,p) ApbDrive{(d)->p##PADDR,(d)->p##PWDATA,(d)->p##PSTRB,(d)->p##PPROT, \
    (d)->p##PSEL,(d)->p##PENABLE,(d)->p##PWRITE,(d)->p##APBACTIVE}
static HostDrive host_at(const Sim& sim) {
    auto* d = sim.dut;
    return {d->resetn, READ_PORT(d,), READ_PORT(d,IM0_), d->PREADY, d->IM0_PREADY};
}
#undef READ_PORT
static void drive_port(ApbPort& p, const ApbDrive& v) {
    p.set_paddr(v.addr); p.set_pwdata(v.value); p.set_pstrb(v.strb); p.set_pprot(v.prot);
    p.set_psel(v.sel); p.set_penable(v.enable); p.set_pwrite(v.write); p.set_apbactive(v.active);
}

// Inductive cone after all four gates have closed. Without another APB write
// the enable register remains zero. The CPU clocked writeback data/selectors
// never advance; chip reset can still reset gpio masks and both aggregators.
// Preserve them: a frozen register-file writer can remain asserted on release.
#include "Vbio_bdma_wrapper_scc_ff__R0_W20.h"
static std::string stopped_cone(Sim& sim) {
    auto* r=sim.dut->rootp;
#define BD(signal) r->bio_bdma_wrapper__DOT__bio_bdma__DOT__##signal
#define CORE(n) r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__##n##__KET____DOT__core
#define GATE(n) BD(mach__BRA__##n##__KET____DOT__icg__DOT__uicg__DOT__EN1)
    if (sim.dut->PSEL || sim.dut->cmatpg
        || BD(sfr_ctrl__DOT__apb_sfr__DOT__sfrdatarr) || BD(sfr_ctrl__DOT__apb_sfr__DOT__sfrdatasr)
        || BD(sfr_ctrl__DOT__self_clear_bits) || BD(a_restart) || BD(a_restart_q)[0] || BD(a_restart_q)[1]
        || BD(sfr_config__DOT__apb_sfr__DOT__sfrdatarr)
        || BD(sfr_io_oe_inv__DOT__apb_sfr__DOT__sfrdatarr) || BD(sfr_io_o_inv__DOT__apb_sfr__DOT__sfrdatarr)
        || BD(en_sync) || GATE(0) || GATE(1) || GATE(2) || GATE(3)) return {};
    std::string key;
    auto add=[&](uint32_t v){key.append(reinterpret_cast<const char*>(&v),sizeof(v));};
    add(sim.dut->fclk); add(sim.dut->resetn);
    add(sim.dut->gpio_dir);add(sim.dut->gpio_out);
    add(r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__gpdir_aggregator->q);
    add(r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_aggregator->q);
    for(auto* c:{CORE(0),CORE(1),CORE(2),CORE(3)}) {
        auto rd=c->__PVT__latched_rd;
        if(!c->__PVT__cpuregs_write || rd<21 || rd>25) {add(0);continue;}
        add(rd);add(c->__PVT__cpuregs_wrdata);add(c->__PVT__cpuregs__DOT__gpio_mask);
    }
    return key;
#undef BD
#undef CORE
#undef GATE
}
