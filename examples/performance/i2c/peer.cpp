// Observe the same master and transactions on the deployed board wrapper.
#include "Vpin_probe.h"
#include "json.hpp"
#include <fstream>
#include <stdexcept>
using json = nlohmann::json;
#include "i2c_peer.hpp"
struct Sim {
    Vpin_probe chip;
    Vpin_probe *dut = &chip;
    std::function<void()> inputs;
    void run_fclk_cycles(unsigned n) {
        while(n--) {
            inputs();
            chip.clk=0; chip.eval(); chip.clk=1; chip.eval();
        }
    }
};
int main(int argc,char**argv){
    if(argc!=3) return 2;
    unsigned rate=std::stoul(argv[1]);
    Sim sim;
    Bus<Sim> bus{sim,25000000,rate};
    sim.inputs=[&]{sim.chip.scl=bus.scl;sim.chip.sda_released=bus.released;};
    sim.chip.reset=1;sim.run_fclk_cycles(16);sim.chip.reset=0;sim.run_fclk_cycles(4096);
    json result={{"reference_mhz",25},{"scl_hz",rate},{"hardware","NOT_TESTED"}};
    transactions(bus,result);
    std::ofstream(argv[2])<<result.dump(2)<<'\n';
}
