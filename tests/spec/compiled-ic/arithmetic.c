#include "bio.h"
#include "case.h"

/* Unsigned feedback accumulator. Only the test build chooses the arithmetic
 * implementation, bus wiring and whether to expose the carry or clipped sum. */
static unsigned add(unsigned old, unsigned level, unsigned *overflow)
{
#if defined(FORM_PREFIX) || defined(FORM_PREFIX_UNROLLED)
    unsigned propagate = old ^ level, generate = old & level;
#if defined(FORM_PREFIX_UNROLLED)
#pragma clang loop unroll(full)
#endif
    for (unsigned offset = 1; offset < WIDTH; offset *= 2) {
        generate |= propagate & (generate << offset);
        propagate &= propagate << offset;
    }
    *overflow = (generate >> (WIDTH - 1)) & 1;
    return (old ^ level ^ (generate << 1)) & MASK;
#elif defined(FORM_MSB)
    unsigned low = (old + level) & MASK;
    /* The high input bits either generate the carry or propagate the
     * carry into the high position, which is observable in the sum bit. */
    unsigned carries = (old & level) | ((old | level) & ~low);
    *overflow = (carries >> (WIDTH - 1)) & 1;
    return low;
#elif defined(FORM_SPLIT)
    const unsigned half = WIDTH / 2, low_mask = (1u << half) - 1;
    unsigned low = (old & low_mask) + (level & low_mask);
    unsigned high = (old >> half) + (level >> half) + (low >> half);
    *overflow = high >> (WIDTH - half);
    return ((low & low_mask) | (high << half)) & MASK;
#else
    unsigned sum = old + level, next = sum & MASK;
#if defined(FAULT_EQUALITY)
    *overflow = next <= old;
#elif defined(FORM_WRAP_OLD)
    *overflow = next < old;
#elif defined(FORM_WRAP_OPERAND)
    *overflow = next < level;
#elif defined(FORM_HEADROOM)
    *overflow = level > MASK - old;
#else
    *overflow = sum > MASK;
#endif
    return next;
#endif
}

void main(void)
{
    unsigned state = 0, output = 0, previous = 0;
#if SERIAL
    unsigned rx = 0, level = 0;
#endif
    set_gpio_mask(INPUTS);
    set_input_pins(INPUTS);
    set_gpio_mask(OUTPUTS);
    write_gpio_pins(0);
    set_output_pins(OUTPUTS);
    for (;;) {
        wait_quantum();
        unsigned pins = read_gpio_pins(), rising = pins & ~previous;
        previous = pins;
        if (!(pins & RUN)) {
            state = output = 0;
        } else if (rising & TICK) {
#if !SERIAL
            unsigned level = read_bus(pins);
#elif defined(FAULT_TRANSPARENT)
            level = rx;
#endif
            unsigned carry;
            state = add(state, level, &carry);
#if CLAMP
            if (carry)
                state = MASK;
#ifdef FAULT_CEILING
            if (state == MASK)
                --state;
#endif
            output = publish(state);
#else
#ifdef FAULT_STICKY
            output |= carry ? OUTPUTS : 0;
#else
            output = carry ? OUTPUTS : 0;
#endif
#endif
        }
#if SERIAL
        if (rising & STORE)
            level = rx;
        if (rising & SHIFT)
            rx = ((rx << 1) | ((pins & DATA) != 0)) & MASK;
#endif
        write_gpio_pins(output);
    }
}
