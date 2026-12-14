#include "bio.h"

enum {
    DATA = 1u << 7,
    SHIFT_CLK = 1u << 4,
    LATCH = 1u << 9,
    RESET_N = 1u << 15,
    TICK = 1u << 6,
    PDM_OUT = 1u << 24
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
            uint8_t next = (uint8_t)(error + level);
            output = next < error ? PDM_OUT : 0;
            error = next;
        }
        if (rising & LATCH)
            level = received;
        if (rising & SHIFT_CLK)
            received = (uint8_t)((received << 1) | ((pins & DATA) != 0));

        write_gpio_pins(output);
    }
}
