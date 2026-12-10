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
static uint32_t w3 = 0u;
static uint32_t w4 = 0u;
static uint32_t w5 = 0u;
static uint32_t w6 = 0u;
static uint32_t w16 = 0u;
static uint32_t w17 = 130816u;
uint32_t bio_output(void) { return w16 & 130816u; }
void bio_step(uint32_t input) {
    const uint32_t n1 = 1u;
    const uint32_t n2 = (((uint32_t)(input)) & 3u) | 0u;
    const uint32_t n5 = (((uint32_t)(w3)) & 3u) | 0u;
    const uint32_t n6 = (((uint32_t)(w4)) & 15u) | 0u;
    const uint32_t n7 = (((uint32_t)(w5)) & 15u) | 0u;
    const uint32_t n8 = (((uint32_t)(w6)) & 1u) | 0u;
    const uint32_t n19 = 130816u;
    const uint32_t n20 = 130816u;
    const uint32_t n21 = 3u;
    const uint32_t n22 = (((uint32_t)(n2 ^ n21)) & 3u) | 0u;
    const uint32_t n23 = (((uint32_t)(n22 & n5)) & 3u) | 0u;
    const uint32_t n24 = 3u;
    const uint32_t n25 = (((uint32_t)(n2 & n24)) & 3u) | 0u;
    const uint32_t n26 = (((uint32_t)(n23 & n1)) & 1u) | 0u;
    const uint32_t n27 = (((uint32_t)(n6 + n26)) & 15u) | 0u;
    const uint32_t n28 = 15u;
    const uint32_t n29 = (((uint32_t)(n27 & n28)) & 15u) | 0u;
    const uint32_t n31 = (((uint32_t)(cut_field(n23,1,1))) & 1u) | 0u;
    const uint32_t n32 = (((uint32_t)(n7 + n31)) & 15u) | 0u;
    const uint32_t n33 = (((uint32_t)(n32 & n28)) & 15u) | 0u;
    const uint32_t n34 = (((uint32_t)(n8 ^ n1)) & 1u) | 0u;
    const uint32_t n35 = 8u;
    const uint32_t n36 = (((uint32_t)(n29 << (n35 & 31u))) & 3840u) | 0u;
    const uint32_t n37 = 12u;
    const uint32_t n38 = (((uint32_t)(n33 << (n37 & 31u))) & 61440u) | 0u;
    const uint32_t n39 = (((uint32_t)(n36 | n38)) & 65280u) | 0u;
    const uint32_t n40 = 16u;
    const uint32_t n41 = (((uint32_t)(n34 << (n40 & 31u))) & 65536u) | 0u;
    const uint32_t n42 = (((uint32_t)(n39 | n41)) & 130816u) | 0u;
    const uint32_t n43 = (((uint32_t)(n42 & n20)) & 130816u) | 0u;
    const uint32_t n45 = 0u;
    const uint32_t n46 = (((uint32_t)(n45 | n43)) & 130816u) | 0u;
    w3 = n25;
    w4 = n29;
    w5 = n33;
    w6 = n34;
    w16 = n46;
    w17 = n19;
}
#ifndef BIO_HOST_TEST
#include "pico/stdlib.h"
#include "hardware/pwm.h"
#include "hardware/clocks.h"
static void publish(void) {
    uint32_t result = bio_output();
    gpio_put_masked(2044u, ((result & 0x0001ff00u) >> 6) | 0u);
}
bool start_bio_sampled(uint divider,uint counts) {
    if (clock_get_hz(clk_sys) != 120000000u || !divider || divider>255 || counts<2 || counts>65536) return false;
    interp_claim_lane_mask(interp0,3);
    interp0->base[0]=0;
    gpio_init_mask(2047u);
    publish();
    gpio_set_dir_out_masked(2044u);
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
        bio_step((pads & 0x00000003u) | 0u);
    }
}
#endif
