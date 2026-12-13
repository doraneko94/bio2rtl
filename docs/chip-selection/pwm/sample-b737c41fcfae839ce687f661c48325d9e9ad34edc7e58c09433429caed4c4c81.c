#include <stdint.h>
#ifdef BIO_HOST_TEST
extern uint32_t cut_hold(unsigned,unsigned,unsigned,uint32_t);
#else
#include "hardware/pio.h"
static inline uint32_t cut_hold(unsigned block,unsigned sm,unsigned enable,uint32_t value) {
    PIO p=pio_get_instance(block);
    pio_sm_put_blocking(p,sm,enable);
    pio_sm_put_blocking(p,sm,value);
    return pio_sm_get_blocking(p,sm);
}
#endif
#ifndef BIO_HOST_TEST
#include "pio-33319eeb95e660a3b95efbd45830b192d8ce87179b5fda99f129bcfa7cf8b047.pio.h"
#endif
#include <stdint.h>
static uint32_t w10 = 0u;
static uint32_t w16 = 0u;
static uint32_t w17 = 256u;
uint32_t bio_output(void) { return w16 & 256u; }
void bio_step(uint32_t input) {
    const uint32_t n2 = (((uint32_t)(input)) & 15u) | 0u;
    const uint32_t n19 = 256u;
    const uint32_t n20 = 256u;
    const uint32_t n22 = 15u;
    const uint32_t n23 = (((uint32_t)(cut_hold(0,0,0,0))) & 15u) | 0u;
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
    if (!pio_can_add_program(pio0,&bio_up_program)) return false;
    uint offset_0_bio_up=pio_add_program(pio0,&bio_up_program);
    { PIO p=pio0; uint sm=0;
      pio_sm_claim(p,sm);
      pio_sm_config c=bio_up_program_get_default_config(offset_0_bio_up);
      if (pio_sm_init(p,sm,offset_0_bio_up,&c)<0) return false;
      pio_sm_put_blocking(p,sm,4294967295u);
      pio_sm_exec(p,sm,pio_encode_pull(false,true));
      pio_sm_exec(p,sm,pio_encode_mov(pio_x,pio_osr));
      pio_sm_set_enabled(p,sm,true); }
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
