// Written after the recognizer freeze. The intended functions are documented
// separately; the compiler receives only the RV32 machine listing.
typedef unsigned u32;
#if HOLDOUT == 1
#define PADS 0x2000u
#elif HOLDOUT == 2
#define PADS 0x1000u
#else
#define PADS 0x100u
#endif
#ifdef HOST
u32 reference_step(u32 pins) {
    static u32 phase, last, confidence;
#else
__attribute__((noreturn)) void _start(void) {
    u32 phase=0, last=0, confidence=0;
    __asm__ volatile("mv x21,zero\n mv x24,%0" :: "r"(PADS));
    for (;;) {
        u32 pins;
        __asm__ volatile("mv x20,zero\n mv %0,x21" : "=r"(pins));
#endif
    u32 active;
#if HOLDOUT == 1
    // Fan drive with a five-bit intensity command on GPIO2..6.
    active=phase<((pins>>2)&31u);
    phase=(phase+1u)&31u;
#elif HOLDOUT == 2
    // Schmitt-like digital qualifier. Set the alarm after six highs,
    // retain through intermediate confidence, clear on draining to zero.
    if (pins & 4) confidence+=confidence<6;
    else confidence-=confidence!=0;
    if (confidence==6) last=1;
    if (!confidence) last=0;
    active=last;
#else
    // Index beacon on the seventh falling edge. Publish for a single sample.
    active=0;
    if (last && !(pins&2)) {
        if (phase==6) { phase=0; active=1; }
        else ++phase;
    }
    last=pins&2;
#endif
#ifdef HOST
    return active ? PADS : 0;
}
#else
        __asm__ volatile("mv x21,%0" :: "r"(active ? PADS : 0));
    }
}
#endif
