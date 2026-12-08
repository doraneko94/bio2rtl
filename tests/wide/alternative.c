// Same published byte interface, with a separately assigned request pad.
#ifndef REQ_PIN
#define REQ_PIN 10
#endif
typedef unsigned word;
static inline word sample(void) {
    word p;
    __asm__ volatile ("mv %0,x21" : "=r"(p));
    return p;
}
__attribute__((noreturn)) void _start(void) {
    word lo = 0;
#if KIND == 2
    word hi = 0;
#endif
    __asm__ volatile ("mv x21,zero\n\tmv x24,%0" :: "r"(0x1ff0000u));
    for (;;) {
        word p;
        do { p = sample(); } while (!(p & (1u << REQ_PIN)));
        word sel = (p >> 7) & 7;
        word b;
#if KIND == 3
        // Two parallel pairs of byte additions, no carry crosses a byte.
        word even = (lo & 0x00ff00ff) + ((p >> 1) & 1) + (((p >> 3) & 1) << 16);
        word odd = ((lo >> 8) & 0x00ff00ff) + ((p >> 2) & 1) + (((p >> 4) & 1) << 16);
        lo = (even & 0x00ff00ff) | ((odd & 0x00ff00ff) << 8);
#elif KIND == 2
        word next = lo + ((p >> 1) & 1);
        hi += next < lo;
        lo = next;
#elif KIND == 1
        lo += (p >> 1) & 1;
#elif KIND == 4
        if (p & 2) lo = lo + lo + ((p >> 5) & 1);
#elif KIND == 5
        if (p & 2) lo = (lo << 1) ^ (0x04c11db7u & (0u - (((lo >> 31) ^ (p >> 5)) & 1)));
#endif
        if (p & 64) {
            lo = 0;
#if KIND == 2
            hi = 0;
#endif
        }
#if KIND == 2
        b = ((sel & 4 ? hi : lo) >> ((sel & 3) * 8)) & 255;
#else
        b = sel < 4 ? ((lo >> ((sel & 3) * 8)) & 255) : 0;
#endif
        __asm__ volatile ("mv x21,%0" :: "r"((b << 16) | 0x01000000u));
        while (sample() & (1u << REQ_PIN)) {}
        __asm__ volatile ("mv x23,%0" :: "r"(0xfeffffffu));
    }
}
