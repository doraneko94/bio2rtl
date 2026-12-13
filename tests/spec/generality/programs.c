// Differential fixtures: the same C step is compiled for a BIO and a host.
// The CLI receives only the linked numeric listing.
typedef unsigned u32;
#if CASE == 1 || CASE == 8 || CASE == 9
#define MASK 0xff00u
#elif CASE == 2
#define MASK 0xff000u
#elif CASE == 5 || CASE == 10
#define MASK 0x300u
#else
#define MASK 0x100u
#endif

#ifdef HOST
u32 reference_step(u32 in) {
    static u32 count, prev, last, phase, shift;
#else
__attribute__((noreturn)) void _start(void) {
    u32 count=0, prev=0, last=0, phase=0, shift=0;
    __asm__ volatile ("mv x21,zero\n mv x24,%0" :: "r"(MASK));
    for (;;) {
        u32 in;
        __asm__ volatile ("mv x20,zero\n mv %0,x21" : "=r"(in));
#endif
    u32 out=0;
#if CASE == 1 || CASE == 9
    // Window of 16 samples. Include a rising edge on the final sample.
    count += in & ~prev & 1;
    u32 previous=prev;
    prev=in;
    phase=(phase+1)&15;
    if (!phase) { last=count; count=0; }
#if CASE == 1
    out=last << 8;
#else
    // Shift the captured result out on falling edges of a second clock.
    if (!phase) shift=last;
    else if ((~in & previous) & 2) shift <<= 1;

    out=(shift & 0x80) << 1;
#endif
#elif CASE == 2
    // Saturating current width, retain the full previous width while measuring.
    if (in & 8) { count=0; last=0; }
    else if (in & 1) { count += count != ~0u; }
    else if (count) { last=count; count=0; }
    out=((last >> (((in>>1)&3)*8))&255) << 12;
#elif CASE == 3 || CASE == 8
    // Count both transitions of A, using B for direction; modulo 256.
    if ((prev^in)&1) count += (in^(in>>1))&1 ? 1u : ~0u;
    prev=in;
#if CASE == 3
    out=(count & 0x80)<<1;
#else
    phase=(phase+1)&15;
    out=((phase<(count & 15))<<8) | ((count & 0x7f)<<9);
#endif
#elif CASE == 4
    phase=(phase+1)&15;
    out=(phase<(in&15))<<8;
#elif CASE == 5 || CASE == 10
    phase=(phase+1)&15;
    out=((phase>=1 && phase<7)<<8) | ((phase>=9 && phase<15)<<9);
#if CASE == 10
    // Previous pulse length masks one side of the complementary PWM.
    if (in & 1) count += count != ~0u;
    else if (count) { last=count; count=0; }
    if (last < 3) out &= ~0x200u;
#endif
#elif CASE == 6
    count += prev & ~in & 1;
    prev=in;
    if (count==5) { out=256; count=0; }
#elif CASE == 7
    // SPI mode 0, selected low. Latch a frame every eight rising edges.
    if (in & 4) { count=0; shift=0; }
    else if ((in & ~prev)&1) {
        shift=(shift<<1)|((in>>1)&1);
        count=(count+1)&7;
        if (!count) last=shift;
    }
    prev=in;
    out=(last & 1)<<8;
#endif
#ifdef HOST
    return out & MASK;
}
#else
        __asm__ volatile ("mv x21,%0" :: "r"(out));
    }
}
#endif
