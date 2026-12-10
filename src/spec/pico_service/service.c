// The state transfer is the exact same generated C used in the host oracle.
#include "pico/stdlib.h"
#include "hardware/clocks.h"
#include "hardware/sync.h"
#include "hardware/structs/systick.h"
#define BIO_HOST_TEST
#include "update.c"
#include "wiring.h"

extern void bio_poll(volatile uint32_t *) __attribute__((noreturn));
__attribute__((noinline, flatten, used))
void __not_in_flash_func(bio_service_work)(void) {
#ifdef BIO_TRACE_SAMPLES
    sio_hw->gpio_set = 1u << 22;
#endif
    uint32_t pads = sio_hw->gpio_in;
    uint32_t result = bio_output();
    sio_hw->gpio_togl = (sio_hw->gpio_out ^ output_wires(result)) & OUTPUT_MASK;
    sio_hw->gpio_oe_set = OUTPUT_MASK;
#ifdef BIO_TRACE_SAMPLES
    sio_hw->gpio_clr = 1u << 22;
#endif
    bio_step(input_wires(pads));
}

int main(void) {
    if (!set_sys_clock_khz(SERVICE_HZ / 1000, true) || clock_get_hz(clk_sys) != SERVICE_HZ)
        panic("clock configuration failed");
    save_and_disable_interrupts();
    gpio_init_mask(INPUT_MASK | OUTPUT_MASK);
#ifdef BIO_TRACE_SAMPLES
    _Static_assert(((INPUT_MASK | OUTPUT_MASK) & (1u << 22)) == 0, "capture marker pin in use");
    gpio_init(22);
    gpio_set_dir(22, GPIO_OUT);
#endif
    gpio_put_masked(OUTPUT_MASK, output_wires(bio_output()));
    // Inputs remain high impedance until the first published sample.
    systick_hw->csr = 0;
    systick_hw->rvr = SAMPLE_COUNTS - 1;
    systick_hw->cvr = 0;
    systick_hw->csr = 5; // processor clock, COUNTFLAG polling, no exception
    bio_poll(&systick_hw->csr);
}
