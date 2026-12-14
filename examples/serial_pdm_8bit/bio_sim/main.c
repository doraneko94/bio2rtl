#include "bio.h"

enum {
    DATA = 1u << 1,
    SHIFT_CLK = 1u << 2,
    LATCH = 1u << 3,
    RESET_N = 1u << 11,
    TICK = 1u << 12,
    PDM_OUT = 1u << 16
};

void main(void)
{
    uint8_t received = 0, level = 0, error = 0;
    uint32_t previous = 0, output = 0;
    const uint32_t inputs = DATA | SHIFT_CLK | LATCH | RESET_N | TICK;

    set_gpio_mask(inputs);
    set_input_pins(inputs);
    set_gpio_mask(PDM_OUT);
    write_gpio_pins(0);
    set_output_pins(PDM_OUT);

    for (;;) {
        wait_quantum();
        uint32_t pins = read_gpio_pins();
        uint32_t rising = pins & ~previous;
        previous = pins;

        /* Consume the previous level before latching, and latch before shifting. */
        if (!(pins & RESET_N)) {
            error = 0;
            output = 0;
        } else if (rising & TICK) {
            unsigned sum = error + level;
            error = (uint8_t)sum;
            output = sum > UINT8_MAX ? PDM_OUT : 0;
        }
        if (rising & LATCH)
            level = received;
        if (rising & SHIFT_CLK)
            received = (uint8_t)((received << 1) | ((pins & DATA) != 0));

        write_gpio_pins(output);
    }
}
