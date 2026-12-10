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
static uint32_t w16 = 0u;
static uint32_t w17 = 16711680u;
uint32_t bio_output(void) { return w16 & 16711680u; }
void bio_step(uint32_t input) {
    const uint32_t n0 = 0u;
    const uint32_t n1 = 1u;
    const uint32_t n2 = (((uint32_t)(input)) & 15u) | 0u;
    const uint32_t n5 = (((uint32_t)(w3)) & 4294967295u) | 0u;
    const uint32_t n6 = (((uint32_t)(w4)) & 4294967295u) | 0u;
    const uint32_t n19 = 16711680u;
    const uint32_t n20 = 16711680u;
    const uint32_t n21 = (((uint32_t)(n2 & n1)) & 1u) | 0u;
    const uint32_t n22 = (((uint32_t)(n0 < n5)) & 1u) | 0u;
    const uint32_t n23 = (((uint32_t)(n21 ^ n1)) & 1u) | 0u;
    const uint32_t n24 = (((uint32_t)(n22 & n23)) & 1u) | 0u;
    const uint32_t n26 = (((uint32_t)(n5 ^ n6)) & 4294967295u) | 0u;
    const uint32_t n27 = (((uint32_t)(n24 ? n26 : n0)) & 4294967295u) | 0u;
    const uint32_t n28 = (((uint32_t)(n6 ^ n27)) & 4294967295u) | 0u;
    const uint32_t n29 = 4294967295u;
    const uint32_t n30 = (((uint32_t)(n5 < n29)) & 1u) | 0u;
    const uint32_t n31 = (((uint32_t)(n5 + n30)) & 4294967295u) | 0u;
    const uint32_t n33 = (((uint32_t)(n21 ? n31 : n0)) & 4294967295u) | 0u;
    const uint32_t n34 = 8u;
    const uint32_t n35 = (((uint32_t)(n2 & n34)) & 8u) | 0u;
    const uint32_t n36 = (((uint32_t)(n35 < n1)) & 1u) | 0u;
    const uint32_t n38 = (((uint32_t)(n36 ? n33 : n0)) & 4294967295u) | 0u;
    const uint32_t n39 = (((uint32_t)(n36 ? n28 : n0)) & 4294967295u) | 0u;
    const uint32_t n41 = 3u;
    const uint32_t n42 = (((uint32_t)(cut_field(n2,1,2))) & 3u) | 0u;
    const uint32_t n43 = (((uint32_t)(n42 << (n41 & 31u))) & 24u) | 0u;
    const uint32_t n44 = (((uint32_t)(n39 >> (n43 & 31u))) & 255u) | 0u;
    const uint32_t n45 = 255u;
    const uint32_t n46 = (((uint32_t)(n44 & n45)) & 255u) | 0u;
    const uint32_t n47 = 16u;
    const uint32_t n48 = (((uint32_t)(n46 << (n47 & 31u))) & 16711680u) | 0u;
    const uint32_t n49 = (((uint32_t)(n48 & n20)) & 16711680u) | 0u;
    const uint32_t n51 = 0u;
    const uint32_t n52 = (((uint32_t)(n51 | n49)) & 16711680u) | 0u;
    w3 = n38;
    w4 = n39;
    w16 = n52;
    w17 = n19;
}
#ifndef BIO_HOST_TEST
#include "pico/stdlib.h"
#include "hardware/pwm.h"
#include "hardware/clocks.h"
static void publish(void) {
    uint32_t result = bio_output();
    gpio_put_masked(4080u, ((result & 0x00ff0000u) >> 12) | 0u);
}
bool start_bio_sampled(uint divider,uint counts) {
    if (clock_get_hz(clk_sys) != 120000000u || !divider || divider>255 || counts<2 || counts>65536) return false;
    interp_claim_lane_mask(interp0,3);
    interp0->base[0]=0;
    gpio_init_mask(4095u);
    publish();
    gpio_set_dir_out_masked(4080u);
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
