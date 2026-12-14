#include "bio.h"
#include "case.h"

void main(void)
{
    unsigned rx = 0, committed = 0, tx = 0, previous = RUN;
    set_gpio_mask(INPUTS);
    set_input_pins(INPUTS);
    set_gpio_mask(OUTPUTS);
    write_gpio_pins(0);
    set_output_pins(OUTPUTS);
    for (;;) {
        wait_quantum();
        unsigned pins = read_gpio_pins(), rising = pins & ~previous;
        previous = pins;
        if (!(pins & RUN))
            tx = committed;
        else if (rising & TICK)
            tx = (tx << 1) & MASK;
        if (rising & STORE) {
            committed = rx;
#ifdef FAULT_OVERWRITE
            tx = committed;
#endif
        }
        if (rising & SHIFT)
            rx = ((rx << 1) | ((pins & DATA) != 0)) & MASK;
        write_gpio_pins((tx & (1u << (WIDTH - 1))) ? OUTPUTS : 0);
    }
}
