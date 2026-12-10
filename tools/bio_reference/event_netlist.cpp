#include "Vevent_netlist.h"
#include <iostream>
// DEL4 inputs are checked to be primary inputs. Their only scheduled updates
// occur 1000 ps after the source changes. Verilator may enqueue an identical
// value on every eval(). After that delay further redundant wakes are inert.
int main() {
    VerilatedContext ctx;
    Vevent_netlist dut(&ctx);
    auto settle = [&]() {
        const auto start = ctx.time();
        for (;;) {
            dut.eval();
            std::cout << "NET " << (ctx.time()-start) << ' ' << dut.oe << ' ' << dut.data << '\n';
            if (!dut.eventsPending() || ctx.time()-start >= 1000) break;
            ctx.time(dut.nextTimeSlot());
        }
        std::cout << "KEY " << VL_TO_STRING(dut.state_bits) << std::endl;
    };
    dut.external_levels = 0;
    dut.reset = 0;
    dut.eval();
    dut.reset = 1;
    settle();
    dut.reset = 0;
    ctx.timeInc(1);
    settle();
    uint32_t levels;
    while (std::cin >> levels) {
        ctx.timeInc(1);
        dut.external_levels = levels;
        settle();
    }
}
