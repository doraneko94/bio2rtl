#include <stdint.h>
#ifdef BIO_HOST_TEST
extern uint32_t cut_field(uint32_t,unsigned,unsigned);
#else
#include "hardware/interp.h"
static inline uint32_t cut_field(uint32_t v,unsigned shift,unsigned width) {
    interp_config cfg=interp_default_config();
    interp_config_set_shift(&cfg,shift);
    interp_config_set_mask(&cfg,0,width-1);
    interp_set_config(interp0,0,&cfg);
    interp0->accum[0]=v;
    return interp0->peek[0];
}
#endif
#include <stdint.h>
static uint32_t w10 = 0u;
static uint32_t w12 = 0u;
static uint32_t w16 = 0u;
static uint32_t w17 = 4128768u;
uint32_t bio_output(void) { return w16 & 4128768u; }
void bio_step(uint32_t input) {
    const uint32_t n0 = 0u;
    const uint32_t n1 = 1u;
    const uint32_t n2 = (((uint32_t)(input)) & 505u) | 0u;
    const uint32_t n12 = (((uint32_t)(w10)) & 63u) | 0u;
    const uint32_t n14 = (((uint32_t)(w12)) & 1u) | 0u;
    const uint32_t n19 = 4128768u;
    const uint32_t n20 = 4128768u;
    const uint32_t n21 = (((uint32_t)(n2 & n1)) & 1u) | 0u;
    const uint32_t n22 = (((uint32_t)(n21 < n1)) & 1u) | 0u;
    const uint32_t n23 = (((uint32_t)(n14 & n22)) & 1u) | 0u;
    const uint32_t n24 = (((uint32_t)(n23 == n0)) & 1u) | 0u;
    const uint32_t n25 = (((uint32_t)(n24 == n0)) & 1u) | 0u;
    const uint32_t n29 = (((uint32_t)(cut_field(n2,3,6))) & 63u) | 0u;
    const uint32_t n30 = (((uint32_t)(n25 ? n29 : n12)) & 63u) | 0u;
    const uint32_t n31 = 16u;
    const uint32_t n32 = (((uint32_t)(n30 << (n31 & 31u))) & 4128768u) | 0u;
    const uint32_t n34 = (((uint32_t)(n32 & n20)) & 4128768u) | 0u;
    const uint32_t n36 = 0u;
    const uint32_t n37 = (((uint32_t)(n36 | n34)) & 4128768u) | 0u;
    w10 = n30;
    w12 = n2;
    w16 = n37;
    w17 = n19;
}
#ifndef BIO_HOST_TEST
#include "pico/stdlib.h"
#include "hardware/pwm.h"
#include "hardware/clocks.h"
static void publish(void) {
    uint32_t result = bio_output();
    gpio_put_masked(8064u, ((result & 0x003f0000u) >> 9) | 0u);
}
bool start_bio_sampled(uint divider,uint counts) {
    if (clock_get_hz(clk_sys) != 120000000u || !divider || divider>255 || counts<2 || counts>65536) return false;
    interp_claim_lane_mask(interp0,3);
    interp0->base[0]=0;
    gpio_init_mask(8191u);
    publish();
    gpio_set_dir_out_masked(8064u);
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
        bio_step((pads & 0x00000001u) | ((pads & 0x0000007eu) << 2) | 0u);
    }
}
#endif
