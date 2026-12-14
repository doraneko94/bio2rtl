#include "bio.h"

enum {
    TICK = 1u << 1,
    RESET_N = 1u << 2,
    INPUT_BUS = (0x0fu << 16) | (3u << 23) | (3u << 26),
    PDM_OUT = 1u << 3
};

/* The eight input bits arrive on GPIO16..19, GPIO23..24 and GPIO26..27. */
static uint8_t read_level(uint32_t pins)
{
    return ((pins >> 16) & 0x0f) | ((pins >> 19) & 0x30) | ((pins >> 20) & 0xc0);
}

void main(void)
{
    uint8_t error = 0;
    uint32_t output = 0;
    uint32_t previous = 0;

    set_gpio_mask(INPUT_BUS | TICK | RESET_N);
    set_input_pins(INPUT_BUS | TICK | RESET_N);
    set_gpio_mask(PDM_OUT);
    write_gpio_pins(0);
    set_output_pins(PDM_OUT);

    for (;;) {
        wait_quantum();
        uint32_t pins = read_gpio_pins();
        uint32_t rising = pins & ~previous;
        previous = pins;

        if (!(pins & RESET_N)) {
            error = 0;
            output = 0;
        } else if (rising & TICK) {
            unsigned sum = error + read_level(pins);
            error = (uint8_t)sum;
            output = sum > UINT8_MAX ? PDM_OUT : 0;
        }
        write_gpio_pins(output);
    }
}
