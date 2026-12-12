#pragma once
template <class Simulator> struct Bus {
    Simulator &sim;
    unsigned hz, rate, elapsed = 0, remainder = 0;
    bool scl = true, released = true;
    unsigned scl_pin = 1u << 16, sda_pin = 1u << 17;
    unsigned ext_gpio = 1u << 18;
    int ack_latency = -1;
    unsigned ack_start = 0;
    bool tracking_ack = false;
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
        if (tracking_ack && ack_latency < 0) {
            while (cycles && !(sim.dut->gpio_dir & sda_pin)) {
                sim.run_fclk_cycles(1);
                ++elapsed; --cycles;
            }
            if (sim.dut->gpio_dir & sda_pin) ack_latency = int(elapsed - ack_start);
        }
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
        scl=false;
        if (bit_index == 0) { ack_start=elapsed; ack_latency=-1; tracking_ack=true; }
        quarter();
    }
    void send(unsigned value, bool ack=true) {
        byte=value;
        for (int i=7;i>=0;--i) {
            bit_index=i; bool b=(byte>>i)&1;
            bit(b,b,false);
        }
        bit_index=8; bit(true,!ack,ack); tracking_ack=false;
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

template<class Simulator,class Result> void transactions(Bus<Simulator>& bus, Result& result) {
    std::string operation;
    try {
        operation="other address NACK"; bus.start(); bus.send(0x86,false); bus.stop();
        operation="DIR output"; bus.write(0,0);
        operation="OUT"; bus.write(1,1);
        if (((bus.sim.dut->gpio_out & bus.sim.dut->gpio_dir)>>18 & 3)!=1 || (bus.sim.dut->gpio_dir>>18 & 3)!=3)
            throw std::runtime_error("output port or direction");
        operation="OUT read"; bus.read(1,1);
        operation="DIR input"; bus.write(0,3);
        if ((bus.sim.dut->gpio_dir>>18 & 3)!=0) throw std::runtime_error("GPIO direction");
        operation="INPUT read"; bus.read(2,1);
        operation="ID read"; bus.read(3,0x20);
        result["status"]="PASS";
    } catch(const std::exception &e) {
        result["witness"]={{"last_tx_byte",bus.byte},{"bit_index_or_8_for_ack",bus.bit_index},
            {"expected_sda",bus.wanted_level},{"expected_target_oe",bus.wanted_drive},
            {"sensed_sda",bool(bus.resolved() & bus.sda_pin)},{"target_oe",bool(bus.sim.dut->gpio_dir & bus.sda_pin)}};
        result["status"]="MISMATCH";result["operation"]=operation;result["difference"]=e.what();
    }
    result["bus_test_aclk"]=bus.elapsed;
    result["observed_data_oe"]={bus.sim.dut->gpio_out,bus.sim.dut->gpio_dir};
    result["last_ack_assertion_after_eighth_fall_clocks"]=bus.ack_latency;
}
