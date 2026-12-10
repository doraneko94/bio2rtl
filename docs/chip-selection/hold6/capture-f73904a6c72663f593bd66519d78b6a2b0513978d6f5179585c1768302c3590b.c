#include "pico/stdlib.h"
#include "hardware/pio.h"
#include "hardware/pwm.h"
#include "hardware/clocks.h"
#include "pio-17d684c9bda4037e25dad5f4c3cbaa5862d43ba2fd14a790e890de20992e3616.pio.h"
bool start_bio_sampled(uint divider,uint counts) {
    if (clock_get_hz(clk_sys)!=120000000u || divider<1 || divider>255 || counts<32 || counts>65536) return false;
    gpio_init(0); gpio_put(0,false); gpio_set_dir(0,true);
    if (!pio_can_add_program(pio0,&bio_parallel_capture_program)) return false;
    uint off=pio_add_program(pio0,&bio_parallel_capture_program); pio_sm_claim(pio0,0);
    pio_sm_config cfg=bio_parallel_capture_program_get_default_config(off);
    sm_config_set_in_pins(&cfg,1); sm_config_set_out_shift(&cfg,true,false,32);
    sm_config_set_out_pins(&cfg,8,6);
    for(uint i=1;i<8;++i) gpio_init(i);
    if(pio_sm_init(pio0,0,off+0,&cfg)<0)return false;
    pio_sm_put_blocking(pio0,0,0u); pio_sm_exec(pio0,0,pio_encode_pull(false,true));
    pio_sm_exec(pio0,0,pio_encode_mov(pio_x,pio_osr));
    pio_sm_set_pins_with_mask(pio0,0,0u,16128u);
    for(uint i=8;i<14;++i)pio_gpio_init(pio0,i);
    pio_sm_set_consecutive_pindirs(pio0,0,8,6,true);
    pio_sm_set_enabled(pio0,0,true);
    pwm_config time=pwm_get_default_config(); pwm_config_set_clkdiv_int(&time,divider);
    pwm_config_set_wrap(&time,counts-1); pwm_init(0,&time,false); pwm_set_chan_level(0,PWM_CHAN_A,counts/2);
    pwm_set_counter(0,counts/2); gpio_set_function(0,GPIO_FUNC_PWM);gpio_set_input_enabled(0,true);
    pwm_set_enabled(0,true); return true;
}
