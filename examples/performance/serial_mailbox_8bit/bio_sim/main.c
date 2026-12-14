#include "bio.h"

enum {
    RX_DATA = 1u << 1,
    RX_CLK = 1u << 2,
    COMMIT = 1u << 3,
    LOAD_TX_N = 1u << 11,
    TX_CLK = 1u << 12,
    TX_DATA = 1u << 16
};

void main(void)
{
    uint8_t received = 0, committed = 0, sending = 0;
    uint32_t previous = LOAD_TX_N;
    const uint32_t inputs = RX_DATA | RX_CLK | COMMIT | LOAD_TX_N | TX_CLK;

    set_gpio_mask(inputs);
    set_input_pins(inputs);
    set_gpio_mask(TX_DATA);
    write_gpio_pins(0);
    set_output_pins(TX_DATA);

    for (;;) {
        wait_quantum();
        uint32_t pins = read_gpio_pins();
        uint32_t rising = pins & ~previous;
        previous = pins;

        /* An in-progress transmission retains its own byte until the next load. */
        if (!(pins & LOAD_TX_N))
            sending = committed;
        else if (rising & TX_CLK)
            sending <<= 1;

        if (rising & COMMIT)
            committed = received;
        if (rising & RX_CLK)
            received = (uint8_t)((received << 1) | ((pins & RX_DATA) != 0));

        write_gpio_pins((sending & 0x80) ? TX_DATA : 0);
    }
}
