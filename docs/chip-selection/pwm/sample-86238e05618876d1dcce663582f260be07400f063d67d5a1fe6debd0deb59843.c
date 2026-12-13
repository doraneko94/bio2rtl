#include <stdint.h>
#include <stdint.h>
static uint32_t w10 = 0u;
static uint32_t w16 = 0u;
static uint32_t w17 = 256u;
uint32_t bio_output(void) { return w16 & 256u; }
void bio_step(uint32_t input) {
    const uint32_t n1 = 1u;
    const uint32_t n2 = (((uint32_t)(input)) & 15u) | 0u;
    const uint32_t n12 = (((uint32_t)(w10)) & 15u) | 0u;
    const uint32_t n19 = 256u;
    const uint32_t n20 = 256u;
    const uint32_t n21 = (((uint32_t)(n12 + n1)) & 15u) | 0u;
    const uint32_t n22 = 15u;
    const uint32_t n23 = (((uint32_t)(n21 & n22)) & 15u) | 0u;
    const uint32_t n24 = (((uint32_t)(n2 & n22)) & 15u) | 0u;
    const uint32_t n25 = (((uint32_t)(n23 < n24)) & 1u) | 0u;
    const uint32_t n26 = 8u;
    const uint32_t n27 = (((uint32_t)(n25 << (n26 & 31u))) & 256u) | 0u;
    const uint32_t n29 = (((uint32_t)(n27 & n20)) & 256u) | 0u;
    const uint32_t n31 = 0u;
    const uint32_t n32 = (((uint32_t)(n31 | n29)) & 256u) | 0u;
    w10 = n23;
    w16 = n32;
    w17 = n19;
}
#ifndef BIO_HOST_TEST
#include "pico/stdlib.h"
#include "hardware/pwm.h"
#include "hardware/clocks.h"
static void publish(void) {
    uint32_t result = bio_output();
    gpio_put_masked(16u, ((result & 0x00000100u) >> 4) | 0u);
}
bool start_bio_sampled(uint divider,uint counts) {
    if (clock_get_hz(clk_sys) != 120000000u || !divider || divider>255 || counts<2 || counts>65536) return false;
    gpio_init_mask(31u);
    publish();
    gpio_set_dir_out_masked(16u);
    pwm_config cfg=pwm_get_default_config();
    pwm_config_set_clkdiv_int(&cfg, divider);
    pwm_config_set_wrap(&cfg, counts-1);
    pwm_init(0, &cfg, false);
    pwm_clear_irq(0);
    pwm_set_enabled(0,true);
    for (;;) {
        while (!(pwm_hw->intr & 1u)) tight_loop_contents();
        pwm_clear_irq(0);
        uint32_t pads=gpio_get_all();
        publish();
        bio_step((pads & 0x0000000fu) | 0u);
    }
}
#endif
