#include "bio.h"
#include "case.h"

/* Compute how far the running value is from wrapping at the requested step.
 * In the wrap case the new residue is the excess beyond that distance. */
void main(void)
{
    unsigned last = 0, residue = 0, result = 0;
#if SERIAL
    unsigned receiving = 0, step = 0;
#endif
    set_gpio_mask(INPUTS);
    set_input_pins(INPUTS);
    set_gpio_mask(OUTPUTS);
    write_gpio_pins(0);
    set_output_pins(OUTPUTS);
    for (;;) {
        wait_quantum();
        unsigned sample = read_gpio_pins(), events = sample & ~last;
        last = sample;
        if (!(sample & RUN)) {
            residue = result = 0;
        } else if (events & TICK) {
#if !SERIAL
            unsigned step = read_bus(sample);
#endif
            unsigned room = MASK - step;
#ifdef FAULT_EQUALITY
            unsigned wrap = residue >= room;
#else
            unsigned wrap = residue > room;
#endif
            if (wrap) {
#if CLAMP
                residue = MASK;
#else
                residue -= room + 1;
#endif
            } else {
                residue += step;
            }
#if CLAMP
#ifdef FAULT_CEILING
            if (residue == MASK)
                residue--;
#endif
            result = publish(residue);
#else
            result = wrap ? OUTPUTS : 0;
#endif
        }
#if SERIAL
        if (events & STORE)
            step = receiving;
        if (events & SHIFT)
            receiving = (2 * receiving + !!(sample & DATA)) & MASK;
#endif
        write_gpio_pins(result);
    }
}
