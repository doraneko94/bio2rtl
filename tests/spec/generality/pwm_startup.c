// Digital SDK-register test for the startup C emitted for the complementary BIO.
// The independent reference owns a high interval and a quiet interval per output.
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
typedef unsigned uint;
typedef struct { uint div, top; } pwm_config;
typedef struct { uint top, div, cnt, cc[2]; } slice;
static slice slices[8];
static uint mux[16], launches;
static struct { uint en; } pwm;
#define pwm_hw (&pwm)
#define clk_sys 0
#define GPIO_FUNC_PWM 4
static uint clock_get_hz(uint clk) { assert(clk == clk_sys); return MODELED_CLK_SYS; }
static pwm_config pwm_get_default_config(void) { return (pwm_config){1,65535}; }
static void pwm_config_set_clkdiv_int(pwm_config *c, uint div) { c->div=div; }
static void pwm_config_set_wrap(pwm_config *c, uint top) { c->top=top; }
static void pwm_init(uint i, const pwm_config *c, bool start) {
    assert(i<2 && !start);
    slices[i]=(slice){.top=c->top,.div=c->div};
    pwm.en &= ~(1u<<i);
}
static void pwm_set_counter(uint i,uint cnt) { assert(i<2); slices[i].cnt=cnt; }
static void pwm_set_chan_level(uint i,uint channel,uint level) {
    assert(i<2 && channel<2); slices[i].cc[channel]=level;
}
static void gpio_set_function(uint pin,uint func) { assert(pin<16); mux[pin]=func; }
static void hw_set_bits(uint *reg,uint mask) {
    assert(reg==&pwm.en && mask==3 && mux[0]==GPIO_FUNC_PWM && mux[2]==GPIO_FUNC_PWM);
    ++launches;
    *reg |= mask;
}
#include GENERATED_C
int main(int argc,char **argv) {
    assert(argc==2);
    uint k=(uint)strtoul(argv[1],NULL,10);
    pwm.en=1u<<5;
    const uint divider = MODELED_CLK_SYS / 1000000;
    assert(!start_bio_sampled(divider-1,k) && pwm.en==(1u<<5) && !launches);
    assert(start_bio_sampled(divider,k) && pwm.en==((1u<<5)|3) && launches==1);
    for(uint tick=0;tick<32*k; ++tick) {
        uint phase=(tick/k)%16;
        for(uint i=0;i<2;++i) {
            slice *s=&slices[i];
            bool expected=i ? phase>=9 && phase<15 : phase>=1 && phase<7;
            assert(s->div==divider && (s->cnt<s->cc[0])==expected && s->top==16*k-1);
            s->cnt=s->cnt==s->top ? 0 : s->cnt+1;
        }
    }
}
