// Pin and cutpoint observations of the stock APB transaction, including host clocks.
#include <iostream>
#define main upstream_cli_main
#include "observe_driver.hpp"
#undef main
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"
#include "Vbio_bdma_wrapper_scc_ff__R0_W20.h"

#define BIO(name) r->bio_bdma_wrapper__DOT__bio_bdma__DOT__##name
#define DIV(name) BIO(mach__BRA__0__KET____DOT__clk_divider__DOT__##name)

int main(int argc,char **argv) try {
    if (argc != 7) return 2;
    std::ifstream manifest(argv[2]), vectors(argv[3]);
    const json rec=json::parse(manifest), vec=json::parse(vectors);
    const unsigned q=std::stoul(argv[5]), variant=std::stoul(argv[6]);
    const auto inputs=vec.at("input").get<std::vector<unsigned>>();
    const auto external=vec.value("external_levels",std::vector<unsigned>{});
    const unsigned dwell=vec.value("level_aclk",1u);
    if (!dwell) return 2;
    const auto live=rec.at("live").get<std::vector<unsigned>>();
    const auto seed=rec.at("seed").get<std::vector<uint32_t>>();
    const unsigned wait=rec.at("wait_pc"), count=inputs.size();
    const auto waits=rec.value("quantum_wait_pcs",std::vector<unsigned>{wait});
    const json epochs=rec.value("epochs",json(nullptr));
    const auto first_live=epochs.is_null() ? live :
        epochs.at("live_by_entry").at(std::to_string(rec.at("sample_pc").get<unsigned>())).get<std::vector<unsigned>>();
    if (!count || q < 4 || q > 65535 || variant > 3) return 2;
    VerilatedContext ctx;
    Sim sim(&ctx,rec.at("reference_clock_hz").get<unsigned>() / 1e6);
    auto *r=sim.dut->rootp;
    auto *c=r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    auto *stage_data=r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_aggregator;
    auto *stage_oe=r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__gpdir_aggregator;
    unsigned rise=0, origin=0, held=0, snaps=0, effective_resets=0, clk=0;
    bool tracing=false, tick=false, core_reset=false, divider_reset=false;
    unsigned last_restart=0, first_pc_zero=0;
    bool halt_before=false;
    const auto image=read_bin_words(argv[1]);
    if (image.size()!=1024) throw std::runtime_error("expected a full IMEM0 bank");
    const auto check_bank=[&]() {
        const auto &mem=BIO(mach__BRA__0__KET____DOT__imem__DOT__gen_RAM_SP_1024_32__DOT__m__DOT__mem);
        for (size_t i=0;i<image.size();++i)
            if (mem[i]!=image[i]) throw std::runtime_error("loaded IMEM0 differs");
    };
    json pre_start_pins=json::array(), core_resets=json::array();
    std::array<uint32_t,2> last_pins={0,0};
    json events=json::array(), timeline=json::array(), ticks=json::array();
    json previous;
    const auto mark=[&](const char *s){timeline.push_back({s,rise});};
    std::ofstream edges(std::string(argv[4])+".edges");
    sim.before_half=[&](Sim &) {
        if (tracing) {
            const unsigned t=rise-origin;
            const unsigned i=std::min(count,(t+q/2)/q);
            const unsigned pins=external.empty() ? inputs[t<q/2 ? (variant==1 && count>1 ? 1 : 0) : i ? i-1 : 0] : external[std::min<size_t>(external.size()-1,t/dwell)];
            sim.dut->gpio_in=(pins & ~sim.dut->gpio_dir) | (sim.dut->gpio_out & sim.dut->gpio_dir);
        }
        halt_before=BIO(quanta_halt)&1;
        divider_reset=BIO(__Vcellinp__mach__BRA__0__KET____DOT__clk_divider__reset);
        clk=BIO(core_clk);
        core_reset=!BIO(__Vcellinp__mach__BRA__0__KET____DOT__core__resetn);
        tick=!sim.dut->fclk && (BIO(penable)&1);
        if (!tracing || !tick) return;
        const bool parked=(BIO(quanta_halt)&1) && std::find(waits.begin(),waits.end(),c->__PVT__reg_pc)!=waits.end();
        json words=json::array();
        for (auto i:first_live) if(i>0 && i<16) words.push_back({i,c->__PVT__cpuregs__DOT__regs[15-i],seed.at(i)});
        ticks.push_back({{"aclk",rise+1},{"parked",parked},{"pc",c->__PVT__reg_pc},
            {"live_actual_seed",words},{"mask",c->__PVT__cpuregs__DOT__gpio_mask},
            {"sync1",BIO(gpio_in_sync0)},{"sync2",BIO(gpio_in_sync1)},
            {"stage",{stage_data->q,stage_oe->q}},{"published",{sim.dut->gpio_out,sim.dut->gpio_dir}}});
        if (parked) ++snaps;
    };
    sim.after_half=[&](Sim &) {
        if (!(clk&1) && (BIO(core_clk)&1) && core_reset) {
            ++effective_resets;
            core_resets.push_back({rise+unsigned(sim.dut->fclk),BIO(mem_valid_d)&1,BIO(dead_cycle)&1,halt_before});
        }
        if (!sim.dut->fclk) return;
        ++rise;
        if (divider_reset) last_restart=rise;
        if (!tracing) {
            std::array<uint32_t,2> pins={sim.dut->gpio_out,sim.dut->gpio_dir};
            if (pins!=last_pins || pre_start_pins.empty()) pre_start_pins.push_back({rise,pins});
            last_pins=pins;
            return;
        }
        if (!first_pc_zero && effective_resets && c->__PVT__cpu_state==0x20 && c->__PVT__reg_pc==0)
            first_pc_zero=rise;
        edges<<std::hex<<sim.dut->gpio_in<<' '<<sim.dut->gpio_out<<' '<<sim.dut->gpio_dir<<'\n';
        if (snaps>2) return;
        json gprs=json::array();
        for (auto i:live) if (i && i<16) gprs.push_back(c->__PVT__cpuregs__DOT__regs[15-i]);
        json row={c->__PVT__reg_pc,c->__PVT__cpu_state,c->__PVT__cpuregs_write,c->__PVT__latched_rd,
            BIO(quanta_halt)&1,BIO(gpio_in_sync0),BIO(gpio_in_sync1),BIO(gpio_in_snapped),
            c->__PVT__cpuregs__DOT__gpio_mask,gprs,stage_data->q,stage_oe->q,
            sim.dut->gpio_out,sim.dut->gpio_dir};
        if(row!=previous || tick) {
            events.push_back({rise,DIV(div_counter),tick,row});
            previous=row;
        }
        if (!held && (BIO(quanta_halt)&1) && c->__PVT__reg_pc==wait) held=rise;
    };
    sim.reset(); mark("reset_done");
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}}); mark("load_done"); check_bank();
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv0").offset,q<<16); mark("qdiv_done");
    auto io=[&](){execute_command(sim,{{"cmd","io_config"},{"sync_bypass",0},{"snap_inputs",0},{"snap_outputs",0}});mark("io_done");};
    if (variant!=2) io();
    if (variant==1) sim.run_fclk_cycles(19);
    origin=rise; tracing=true; mark("before_start_apb");
    if (variant==3) {
        // Restart the divider while core zero remains stopped. Its later
        // enable/reset must still leave time to park before the useful snap.
        sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_ctrl").offset,0x100);
        mark("divider_restart_only_done");
        sim.run_fclk_cycles(37);
    }
    execute_command(sim,{{"cmd","start"},{"cores",{0}},{"clkdiv_restart",variant!=3}});
    mark("start_done");
    if (variant==2) io();
    sim.run_fclk_cycles(q*(count+2));
    check_bank();
    std::ofstream out(argv[4]);
    out<<json({{"period",q},{"origin",origin},{"end_aclk",rise},{"host",timeline},
        {"first_pc_zero_operand",first_pc_zero},{"imem0_words_checked_at_load_and_end",image.size()},{"last_divider_reset",last_restart},{"pre_start_pins",pre_start_pins},{"core_reset_aclk_pending_dead",core_resets},{"effective_core_reset_edges",effective_resets},{"first_park",held},{"parked_ticks",snaps},
        {"ticks",ticks},{"changes",events},
        {"row_fields",{"pc","cpu_state","write","rd","halt","sync1","sync2","snap","mask","live_gpr","stage_data","stage_oe","data","oe"}}}).dump()<<'\n';
    return out&&edges?0:1;
} catch(const std::exception &e){std::cerr<<e.what()<<'\n';return 1;}
