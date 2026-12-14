// Exercise the emitted SDK loop, including the reported BIO-to-board wiring.
// Model one wrap per poll; this test does not measure service time.
#include <assert.h>
#include <setjmp.h>
#include <stdbool.h>
#include <stdint.h>
typedef unsigned uint;
typedef struct { uint div, top; } pwm_config;
static struct { uint intr; } pwm;
#define pwm_hw (&pwm)
#define clk_sys 0
#define HOST
#include "programs.c"
#include "pins.h"

static jmp_buf finished;
static uint sample, pending, period, polls, reads, publications;
static uint initialized, outputs, drive, latch = 1u << 31;
static bool enabled;

static uint board_bits(uint bio) {
    uint pins = 0;
    for (uint i = 0; i < sizeof routes / sizeof routes[0]; ++i) {
        if (bio & (1u << routes[i][0])) pins |= 1u << routes[i][1];
    }
    return pins;
}
static uint system_clock = MODELED_CLK_SYS;
static uint clock_get_hz(uint clk) { assert(clk == clk_sys); return system_clock; }
static pwm_config pwm_get_default_config(void) { return (pwm_config){1, 65535}; }
static void pwm_config_set_clkdiv_int(pwm_config *cfg, uint div) { cfg->div = div; }
static void pwm_config_set_wrap(pwm_config *cfg, uint top) { cfg->top = top; }
static void pwm_init(uint slice, const pwm_config *cfg, bool start) {
    assert(slice == 0 && cfg->div == 3 && cfg->top == 255 && !start);
    period = cfg->div * (cfg->top + 1);
}
static void pwm_set_enabled(uint slice, bool enable) {
    assert(slice == 0 && enable && period == 768 && !enabled);
    enabled = true;
}
static void pwm_clear_irq(uint slice) { assert(slice == 0); pwm.intr &= ~1u; }
static void gpio_init_mask(uint mask) {
    assert(!initialized && mask == board_bits(~0u));
    initialized = mask;
}
static void gpio_set_dir_out_masked(uint mask) {
    assert(publications == 1 && !enabled && mask == outputs);
    drive |= mask;
}
static void tight_loop_contents(void) {
    assert(enabled && pwm.intr == 0 && reads == polls && publications == polls + 1);
    if (polls == 4096) longjmp(finished, 1);
    pwm.intr = 1;
    ++polls;
}
static uint gpio_get_all(void) {
    assert(enabled && !pwm.intr && ++reads == polls);
    // Include held levels, walking transitions and decorrelated input bits.
    static uint random = 533u;
    random ^= random << 13;
    random ^= random >> 17;
    random ^= random << 5;
    sample = polls < 32 ? 0 : polls < 128 ? 1 : polls < 512 ? polls : random;
    return (board_bits(sample) & ~drive) | (latch & drive);
}
static void gpio_put_masked(uint mask, uint bits) {
    assert(initialized && mask == outputs && !(bits & ~mask));
    assert(bits == board_bits(pending & MASK));
    latch = (latch & ~mask) | bits;
    assert(latch & (1u << 31));
    if (enabled) {
        assert(drive == (outputs | (1u << 31)) && reads == polls);
        pending = reference_step(sample);
    }
    ++publications;
}
#include GENERATED_C
int main(void) {
    drive = 1u << 31;
    outputs = board_bits(MASK);
    assert(outputs && !start_bio_sampled(0, 256) && !start_bio_sampled(3, 1));
    --system_clock;
    assert(!start_bio_sampled(3, 256) && !initialized && !enabled);
    ++system_clock;
    if (!setjmp(finished)) {
        start_bio_sampled(3, 256);
        assert(0);
    }
    assert(publications == 4097 && enabled);
}
