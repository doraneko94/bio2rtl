// AVR32DA28, normal TCA counting, default 4 MHz OSCHF; no main prescaler.
// The device startup initializes .data/.bss and leaves these resources unused.
#include <avr/io.h>
#include <avr/interrupt.h>
#include "update.c"
#include "wiring.h"
__attribute__((used,noinline,flatten))
void bio_service_work(void) {
    TCA0.SINGLE.INTFLAGS = TCA_SINGLE_OVF_bm;
    uint32_t pads = VPORTA.IN;
    VPORTA.OUT = (VPORTA.OUT & ~OUTPUT_MASK) | output_wires(bio_output());
    PORTA.DIRSET = OUTPUT_MASK;
    bio_step(input_wires(pads));
}
int main(void) {
    cli();
    PORTA.DIRCLR = INPUT_MASK | OUTPUT_MASK;
    TCA0.SINGLE.CTRLA = 0;
    TCA0.SINGLE.CTRLB = TCA_SINGLE_WGMODE_NORMAL_gc;
    TCA0.SINGLE.CNT = 0;
    TCA0.SINGLE.PER = SAMPLE_COUNTS - 1;
    TCA0.SINGLE.INTFLAGS = TCA_SINGLE_OVF_bm;
    TCA0.SINGLE.CTRLA = TCA_SINGLE_CLKSEL_DIV1_gc | TCA_SINGLE_ENABLE_bm;
    for (;;) {
        while (!(TCA0.SINGLE.INTFLAGS & TCA_SINGLE_OVF_bm)) {}
        bio_service_work();
    }
}
