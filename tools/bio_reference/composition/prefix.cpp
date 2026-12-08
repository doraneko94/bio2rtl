// Observe an unmodified model. No internal register or RAM cell is assigned.
#include <iostream>
#include "Vbio_bdma_wrapper___024root.h"
#include "Vbio_bdma_wrapper_picorv32__pi2.h"
#define main upstream_cli_main
#include "observe_driver.hpp"
#undef main
#include "../trace_pins.hpp"

static json read_json(const std::string &path) {
    std::ifstream input(path);
    return json::parse(input);
}
int main(int argc, char **argv) {
    const char *transfer_dir=std::getenv("BIO2RTL_PREFIX_TRANSFERS");
    if (argc!=4 || !transfer_dir || std::string(argv[3])!="1") return 2;
    const char *retain=std::getenv("BIO2RTL_PREFIX_RETAIN_DIVIDER");
    const bool retain_divider=retain && std::string(retain)=="1";
    std::ifstream stimulus(argv[2]);
    uint32_t first;
    if (!(stimulus >> std::hex >> first)) return 2;
    const auto words = read_bin_words(argv[1]);
    const std::string dir = transfer_dir;
    const auto control = read_json(dir + "/handshake/result.json");
    const auto transfers = read_json(dir + "/transfers.json");
    const auto boot = transfers.at("segments").at(0);
    if (boot.at("entry") != 0 || boot.at("targets").size() != 1) return 2;
    const unsigned ready = boot.at("targets").at(0);
    const unsigned req = control.at("request");
    const auto &initial = control.at("initial");
    VerilatedContext ctx;
    Sim sim(&ctx, 1);
    auto *r = sim.dut->rootp;
    auto *c = r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__core;
    unsigned rise = 0, have_reset = 0, boundary_visits = 0, ram_commands = 0;
    unsigned fclk = 0, old_clock = 0, resetn = 0, old_data = 0, old_oe = 0;
    bool readback_done = false, write_enable = false, quantum_hold = false;
    json resets = json::array(), pins = json::array(), visits = json::array();
    if ((first>>req)&1) return 2;
    sim.dut->gpio_in = first;
    std::array<Vbio_bdma_wrapper_picorv32__pi2*,3> peers{
        r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__1__KET____DOT__core,
        r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__2__KET____DOT__core,
        r->__PVT__bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__3__KET____DOT__core};
    unsigned peer_edges=0, active_clock_gaps=0;
    unsigned successive_resets=0, longest_reset_run=0;
    sim.before_half = [&](Sim &) {
        fclk = sim.dut->fclk;
        old_clock = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk;
        resetn = r->bio_bdma_wrapper__DOT__bio_bdma__DOT____Vcellinp__mach__BRA__0__KET____DOT__core__resetn;
        write_enable = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__ram_wr_en[0];
        quantum_hold = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__quanta_halt & 1;
    };
    sim.after_half = [&](Sim &) {
        if (!fclk && sim.dut->fclk) {
            ++rise;
            if (readback_done && write_enable) ++ram_commands;
        }
        const uint32_t data = sim.dut->gpio_out, oe = sim.dut->gpio_dir;
        if (pins.empty() || data != old_data || oe != old_oe)
            pins.push_back({{"tick_ps",sim.time_ps},{"data",data},{"oe",oe}});
        old_data = data;
        old_oe = oe;
        const unsigned clock=r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk;
        peer_edges+=__builtin_popcount((~old_clock & clock) & 14u);
        if (have_reset && !fclk && sim.dut->fclk && !(~old_clock & clock & 1))
            ++active_clock_gaps;
        if (!readback_done || (old_clock & 1) || !(r->bio_bdma_wrapper__DOT__bio_bdma__DOT__core_clk & 1)) return;
        if (!resetn) {
            longest_reset_run=std::max(longest_reset_run,++successive_resets);
            ++have_reset;
            active_clock_gaps=0;
            const bool pending = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__mem_valid_d & 1;
            const bool dead = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__dead_cycle & 1;
            if (pending || dead) throw std::runtime_error("idle response premise absent after reset edge");
            const auto &mem = r->bio_bdma_wrapper__DOT__bio_bdma__DOT__mach__BRA__0__KET____DOT__imem__DOT__gen_RAM_SP_1024_32__DOT__m__DOT__mem;
            for (size_t i=0; i<words.size(); ++i)
                if (mem[i] != words[i]) throw std::runtime_error("verified prefix changed");
            resets.push_back({{"tick_ps",sim.time_ps},{"quantum_hold_before_edge",quantum_hold},
                {"pending",pending},{"dead",dead}});
        } else successive_resets=0;
        if (!have_reset || c->__PVT__cpu_state != 0x20 || c->__PVT__reg_pc != ready) return;
        for (const std::string name : control.at("live_words")) {
            if (name[0] == 'x') {
                const unsigned reg = std::stoul(name.substr(1));
                if (reg < 1 || reg > 15 || c->__PVT__cpuregs__DOT__regs[15-reg] != initial.at(reg).get<uint32_t>())
                    throw std::runtime_error("live GPR at ready differs from mapped reset");
            }
        }
        if ((r->bio_bdma_wrapper__DOT__bio_bdma__DOT__gpio_in_sync1 >> req) & 1)
            throw std::runtime_error("synchronized request not idle");
        if (c->__PVT__cpuregs__DOT__gpio_mask != initial.at(18).get<uint32_t>())
            throw std::runtime_error("initial GPIO mask mismatch");
        // The output pad publishes the aggregation one ACLK later. Record the
        // settled ready boundary separately from the boot-to-ready transition.
        if (boundary_visits && (data != initial.at(16).get<uint32_t>() || oe != initial.at(17).get<uint32_t>()))
            throw std::runtime_error("settled data/OE mismatch");
        if (++boundary_visits <= 2) visits.push_back({{"tick_ps",sim.time_ps},{"data",data},{"oe",oe}});
    };
    sim.reset();
    execute_command(sim, {{"cmd","load"},{"core",0},{"bin",argv[1]}});
    for (size_t i=0; i<words.size(); ++i)
        if (sim.apb_read(sim.ports.at("imem0"),4*i) != words[i])
            throw std::runtime_error("APB readback mismatch");
    readback_done = true;
    const auto read_end = sim.time_ps;
    if (retain_divider) {
        sim.apb_write(sim.ports.at("sfr"), SFR.at("sfr_ctrl").offset, 0x011);
    } else {
        execute_command(sim, {{"cmd","start"},{"cores",{0}}});
    }
    sim.run_fclk_cycles(256);
    if (!have_reset || ram_commands || peer_edges || active_clock_gaps || boundary_visits<2) return 1;
    if (retain_divider && longest_reset_run<2) return 1;
    for (auto *peer : peers)
        if (peer->__PVT__cpu_state!=0) return 1;
    std::ofstream out("result.json");
    out << json({{"status","PASS"},{"kind","finite reachable prefix, default two-state simulator"},
        {"control_word",retain_divider ? 0x011 : 0x111},{"longest_consecutive_reset_edges",longest_reset_run},
        {"readback_words",words.size()},{"readback_complete_ps",read_end},{"reset_edges",resets},
        {"ram_write_commands_after_readback",ram_commands},{"all_gpio_changes",pins},
        {"ready_pc",ready},{"first_two_ready_visits",visits},{"ready_visits",boundary_visits},
        {"fclk_rises",rise},{"unused_cores_started",false},{"inactive_core_clock_edges",peer_edges},
        {"inactive_core_states",{0,0,0}},{"active_clock_gaps_since_last_reset",active_clock_gaps}}).dump(2) << '\n';
    out.close();
    if (!out) return 2;
    sim.before_half={};
    sim.after_half={};
    return trace_pins(sim,stimulus,1);
}
