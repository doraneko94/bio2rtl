// Measurement firmware for an exclusively owned Pico/Pico 2 with 12 MHz XOSC.
#include "pico/stdlib.h"
#include "hardware/clocks.h"
bool start_bio_sampled(uint divider, uint counts);

int main(void) {
    if (!set_sys_clock_khz(120000, true) ||
        !start_bio_sampled(SAMPLE_DIV, SAMPLE_COUNTS)) {
        panic("Cannot start the selected BIO replacement");
    }
    for (;;) tight_loop_contents();
}
