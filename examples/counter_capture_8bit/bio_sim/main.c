#include "bio.h"

enum {
    COUNT = 1u << 1,
    CAPTURE = 1u << 2,
    RESET = 1u << 3
};

/* D0..D3 use GPIO16..19, D4..D5 use GPIO23..24, D6..D7 use GPIO26..27. */
static uint32_t output_pins(uint8_t byte)
{
    return ((uint32_t)(byte & 0x0f) << 16)
         | ((uint32_t)(byte & 0x30) << 19)
         | ((uint32_t)(byte & 0xc0) << 20);
}

void main(void)
{
    uint8_t count = 0, captured = 0;
    uint32_t previous = COUNT;

    set_gpio_mask(COUNT | CAPTURE | RESET);
    set_input_pins(COUNT | CAPTURE | RESET);
    set_gpio_mask(output_pins(UINT8_MAX));
    write_gpio_pins(0);
    set_output_pins(output_pins(UINT8_MAX));

    for (;;) {
        wait_quantum();
        uint32_t pins = read_gpio_pins();
        if (pins & RESET) {
            count = 0;
            captured = 0;
        } else {
            if (previous & ~pins & COUNT)
                ++count;
            if (pins & ~previous & CAPTURE)
                captured = count;  /* A simultaneous capture sees the increment. */
        }
        previous = pins;
        write_gpio_pins(output_pins(captured));
    }
}
