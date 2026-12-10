// Pico SDK 2.2.0. Run once after chip reset on exclusively owned hardware.
#include "pico/stdlib.h"
#include "hardware/pio.h"
#include "hardware/pwm.h"
#include "hardware/clocks.h"
#include "pio-78412e60599f8e7e528c6890f5b26e6e5346c7c0cd9c3a7ad4d977f3eb360cfa.pio.h"
#include "pio-afe7a24f8dbcb8ba2fce072e9ff67ef361dcdeb193412677bd49ce79d9c1aa07.pio.h"

bool start_bio_sampled(uint divider, uint counts) {
    if (clock_get_hz(clk_sys) != 120000000u || divider < 1 || divider > 255 || counts < 32 || counts > 65536) return false;
    gpio_init(0);
    gpio_put(0, false);
    gpio_set_dir(0, GPIO_OUT);
    gpio_set_input_enabled(0, true);
    if (pio_add_program_at_offset(pio0, &strobed_counter_falling_program, 0) < 0) return false;
    {
        PIO p = pio0;
        const uint sm = 0;
        pio_sm_claim(p, sm);
        pio_sm_config c = strobed_counter_falling_program_get_default_config(0);
        sm_config_set_clkdiv(&c, 1.0f);
        sm_config_set_out_pins(&c, 2, 4);
        gpio_init(1);
        gpio_set_input_enabled(1, true);
        sm_config_set_jmp_pin(&c, 1);
        if (pio_sm_init(p, sm, 0 + 0, &c) < 0) return false;
        for (uint pin = 2; pin < 2 + 4; ++pin) pio_gpio_init(p, pin);
        pio_sm_set_pins_with_mask(p, sm, 0, (uint32_t)(((1ull << 4) - 1) << 2));
        pio_sm_set_consecutive_pindirs(p, sm, 2, 4, true);
        pio_sm_put_blocking(p, sm, 0u);
        pio_sm_exec(p, sm, pio_encode_pull(false, true));
        pio_sm_exec(p, sm, pio_encode_mov(pio_y, pio_osr));
        pio_sm_exec(p, sm, pio_encode_mov_not(pio_x, pio_null));
        pio_sm_exec(p, sm, pio_encode_mov(pio_isr, pio_null));
    }
    {
        PIO p = pio0;
        const uint sm = 1;
        pio_sm_claim(p, sm);
        pio_sm_config c = strobed_counter_falling_program_get_default_config(0);
        sm_config_set_clkdiv(&c, 1.0f);
        sm_config_set_out_pins(&c, 7, 4);
        gpio_init(6);
        gpio_set_input_enabled(6, true);
        sm_config_set_jmp_pin(&c, 6);
        if (pio_sm_init(p, sm, 0 + 0, &c) < 0) return false;
        for (uint pin = 7; pin < 7 + 4; ++pin) pio_gpio_init(p, pin);
        pio_sm_set_pins_with_mask(p, sm, 0, (uint32_t)(((1ull << 4) - 1) << 7));
        pio_sm_set_consecutive_pindirs(p, sm, 7, 4, true);
        pio_sm_put_blocking(p, sm, 0u);
        pio_sm_exec(p, sm, pio_encode_pull(false, true));
        pio_sm_exec(p, sm, pio_encode_mov(pio_y, pio_osr));
        pio_sm_exec(p, sm, pio_encode_mov_not(pio_x, pio_null));
        pio_sm_exec(p, sm, pio_encode_mov(pio_isr, pio_null));
    }
    if (pio_add_program_at_offset(pio0, &strobed_toggle_program, 15) < 0) return false;
    {
        PIO p = pio0;
        const uint sm = 2;
        pio_sm_claim(p, sm);
        pio_sm_config c = strobed_toggle_program_get_default_config(15);
        sm_config_set_clkdiv(&c, 1.0f);
        sm_config_set_out_pins(&c, 11, 1);
        if (pio_sm_init(p, sm, 15 + 0, &c) < 0) return false;
        for (uint pin = 11; pin < 11 + 1; ++pin) pio_gpio_init(p, pin);
        pio_sm_set_pins_with_mask(p, sm, 0, (uint32_t)(((1ull << 1) - 1) << 11));
        pio_sm_set_consecutive_pindirs(p, sm, 11, 1, true);
        pio_sm_put_blocking(p, sm, 0u);
        pio_sm_exec(p, sm, pio_encode_pull(false, true));
        pio_sm_exec(p, sm, pio_encode_mov(pio_y, pio_osr));
        pio_sm_exec(p, sm, pio_encode_mov_not(pio_x, pio_null));
        pio_sm_exec(p, sm, pio_encode_mov(pio_isr, pio_null));
    }
    pwm_config cfg = pwm_get_default_config();
    pwm_config_set_clkdiv_int(&cfg, divider);
    pwm_config_set_wrap(&cfg, counts - 1);
    pwm_init(0, &cfg, false);
    pwm_set_chan_level(0, PWM_CHAN_A, counts / 2);
    pwm_set_counter(0, counts / 2);
    gpio_set_function(0, GPIO_FUNC_PWM);
    pio_sm_set_enabled(pio0, 0, true);
    pio_sm_set_enabled(pio0, 1, true);
    pio_sm_set_enabled(pio0, 2, true);
    busy_wait_us_32(2); // Workers reach WAIT with GP0 low.
    pwm_set_enabled(0, true);
    return true;
}
