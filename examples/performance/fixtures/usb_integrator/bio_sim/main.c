#include "bio.h"

enum {
    TICK = 1u << 1,
    RESET_N = 1u << 2,
    INPUT_BUS = (0x0fu << 16) | (3u << 23) | (3u << 26)
};

/* The eight input bits arrive on GPIO16..19, GPIO23..24 and GPIO26..27. */
static uint8_t read_delta(uint32_t pins)
{
    return ((pins >> 16) & 0x0f) | ((pins >> 19) & 0x30) | ((pins >> 20) & 0xc0);
}

static uint32_t output_pins(uint8_t total)
{
    /* TOTAL[0..7] maps to GPIO3, 4, 5, 12, 25, 28, 13 and 14. */
    return ((uint32_t)(total & 0x07) << 3)
         | ((uint32_t)(total & 0x08) << 9)
         | ((uint32_t)(total & 0x10) << 21)
         | ((uint32_t)(total & 0x20) << 23)
         | ((uint32_t)(total & 0xc0) << 7);
}

void main(void)
{
    uint8_t total = 0;
    uint32_t previous = 0;

    set_gpio_mask(INPUT_BUS | TICK | RESET_N);
    set_input_pins(INPUT_BUS | TICK | RESET_N);
    set_gpio_mask(output_pins(UINT8_MAX));
    write_gpio_pins(0);
    set_output_pins(output_pins(UINT8_MAX));

    for (;;) {
        wait_quantum();
        uint32_t pins = read_gpio_pins();
        uint32_t rising = pins & ~previous;
        previous = pins;

        if (!(pins & RESET_N)) {
            total = 0;
        } else if (rising & TICK) {
            unsigned sum = total + read_delta(pins);
            total = sum > UINT8_MAX ? UINT8_MAX : (uint8_t)sum;
        }
        write_gpio_pins(output_pins(total));
    }
}
