// Drive one accepted sample per edge and check the old-bank pad publication.
#include "Vbio_sampled.h"
#include <cstdint>
#include <fstream>
#include <iostream>
#include <string>

int main(int argc, char** argv) {
    if (argc != 2 && argc != 3) return 2;
    const unsigned spacing = argc == 3 ? std::stoul(argv[2]) : 1;
    if (spacing == 0) return 2;
    std::ifstream vectors(argv[1]);
    if (!vectors) return 2;
    Vbio_sampled dut;
    auto step = [&] { dut.clk = 0; dut.eval(); dut.clk = 1; dut.eval(); };
    dut.restart = 1; dut.sample_enable = 1; dut.sampled_gpio = 0;
    step();
    dut.restart = 0;
    uint32_t x, data, oe, previous_data = 0, previous_oe = 0;
    unsigned count = 0;
    while (vectors >> std::hex >> x >> data >> oe) {
        dut.sample_enable = 1; dut.sampled_gpio = x; step();
        if (count && (dut.pad_oe != previous_oe || (dut.pad_data & previous_oe) != previous_data)) {
            std::cerr << "sample " << count - 1 << " got " << std::hex << dut.pad_data << "/" << dut.pad_oe
                      << " expected " << previous_data << "/" << previous_oe << "\n";
            return 1;
        }
        const uint32_t published_data = dut.pad_data, published_oe = dut.pad_oe;
        dut.sample_enable = 0; dut.sampled_gpio = ~x;
        for (unsigned edge = 1; edge < spacing; ++edge) {
            step();
            if (dut.pad_oe != published_oe || dut.pad_data != published_data) return 1;
        }
        previous_data = data; previous_oe = oe; ++count;
    }
    dut.sample_enable = 1; dut.sampled_gpio = 0; step();
    if (!vectors.eof() || !count || dut.pad_oe != previous_oe || (dut.pad_data & previous_oe) != previous_data)
        return 1;
    std::cout << count << " DATA/OE samples matched\n";
}
