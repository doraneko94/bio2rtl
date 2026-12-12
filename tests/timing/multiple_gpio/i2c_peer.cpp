// An external open-drain peer for the unmodified APB model. It drives only
// master pins; ACK, read data and output enable are observed on the bus.
#include <iostream>
#define main upstream_cli_main
#include "observe_driver.hpp"
#undef main

struct Bus {
    Sim &sim;
    unsigned hz, rate, elapsed = 0, remainder = 0;
    bool scl = true, released = true;
    unsigned scl_pin = 1u << 16, sda_pin = 1u << 17;
    unsigned ext_gpio = 1u << 18;
    unsigned byte = 0, bit_index = 0;
    bool wanted_level = true, wanted_drive = false;
    unsigned resolved() const {
        auto en = sim.dut->gpio_dir, d = sim.dut->gpio_out;
        auto ext = (scl ? scl_pin : 0) | (released ? sda_pin : 0) | ext_gpio;
        return (ext & ~en) | (d & en & (ext | ~sda_pin));
    }
    void quarter(unsigned n = 1) {
        remainder += hz * n;
        unsigned cycles = remainder / (4 * rate);
        remainder %= 4 * rate;
        sim.run_fclk_cycles(cycles);
        elapsed += cycles;
    }
    void start() {
        released=true; quarter(); scl=true; quarter(2);
        released=false; quarter(2); scl=false; quarter();
    }
    void stop() {
        released=false; quarter(); scl=true; quarter(2);
        released=true; quarter(2);
        if (sim.dut->gpio_dir & sda_pin) throw std::runtime_error("SDA still driven after STOP");
    }
    void bit(bool master, bool expected, bool drives) {
        wanted_level=expected; wanted_drive=drives;
        released=master; quarter(); scl=true;
        for (unsigned i=0;i<2;++i) {
            if (!!(resolved() & sda_pin)!=expected || !!(sim.dut->gpio_dir & sda_pin)!=drives ||
                ((sim.dut->gpio_out & sim.dut->gpio_dir & sda_pin)!=0))
                throw std::runtime_error("SDA level or OE on SCL high");
            quarter();
        }
        scl=false; quarter();
    }
    void send(unsigned value, bool ack=true) {
        byte=value;
        for (int i=7;i>=0;--i) {
            bit_index=i; bool b=(byte>>i)&1;
            bit(b,b,false);
        }
        bit_index=8; bit(true,!ack,ack);
    }
    void write(unsigned reg,unsigned value) { start(); send(0x84); send(reg); send(value); stop(); }
    void read(unsigned reg,unsigned value) {
        start(); send(0x84); send(reg); start(); send(0x85);
        for(int i=7;i>=0;--i) {
            bool b=(value>>i)&1;
            bit(true,b,!b);
        }
        bit(true,true,false); stop();
    }
};

int main(int argc,char **argv) try {
    if (argc!=5) return 2;
    unsigned mhz=std::stoul(argv[2]), rate=std::stoul(argv[3]);
    VerilatedContext ctx;
    Sim sim(&ctx,mhz);
    Bus bus{sim,mhz*1000000,rate};
    sim.before_half=[&](Sim &){sim.dut->gpio_in=bus.resolved();};
    sim.reset();
    execute_command(sim,{{"cmd","load"},{"core",0},{"bin",argv[1]}});
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_config").offset,0);
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_sync_bypass").offset,0);
    sim.apb_write(sim.ports.at("sfr"),SFR.at("sfr_qdiv0").offset,1u<<16);
    execute_command(sim,{{"cmd","start"},{"cores",{0}},{"clkdiv_restart",true}});
    sim.run_fclk_cycles(4096);
    json result={{"reference_mhz",mhz},{"scl_hz",rate},{"boot_observation_clocks",4096},
        {"quantum_divider",1},{"snap",false},{"sync_bypass",0},{"hardware","NOT_TESTED"}};
    std::string operation;
    try {
        operation="other address NACK"; bus.start(); bus.send(0x86,false); bus.stop();
        operation="DIR output"; bus.write(0,0);
        operation="OUT"; bus.write(1,1);
        if (((sim.dut->gpio_out & sim.dut->gpio_dir)>>18 & 3)!=1 || (sim.dut->gpio_dir>>18 & 3)!=3)
            throw std::runtime_error("output port or direction");
        operation="OUT read"; bus.read(1,1);
        operation="DIR input"; bus.write(0,3);
        if ((sim.dut->gpio_dir>>18 & 3)!=0) throw std::runtime_error("GPIO direction");
        operation="INPUT read"; bus.read(2,1);
        operation="ID read"; bus.read(3,0x20);
        result["status"]="PASS";
    } catch(const std::exception &e) {
        result["witness"]={{"last_tx_byte",bus.byte},{"bit_index_or_8_for_ack",bus.bit_index},
            {"expected_sda",bus.wanted_level},{"expected_target_oe",bus.wanted_drive},
            {"sensed_sda",bool(bus.resolved() & bus.sda_pin)},{"target_oe",bool(sim.dut->gpio_dir & bus.sda_pin)}};
        result["status"]="MISMATCH";result["operation"]=operation;result["difference"]=e.what();
    }
    result["bus_test_aclk"]=bus.elapsed;
    result["observed_data_oe"]={sim.dut->gpio_out,sim.dut->gpio_dir};
    std::ofstream(argv[4])<<result.dump(2)<<'\n';
    return 0;
} catch(const std::exception &e) { std::cerr<<e.what()<<'\n';return 1; }
