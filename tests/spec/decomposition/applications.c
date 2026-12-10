// New application cohort. Only the linked RV32 listing is passed to bio2spec.
typedef unsigned word;
#if APP == 1 || APP == 3 || APP == 4 || APP == 5 || APP == 6 || APP == 7
#define MASK (1u << 12)
#elif APP == 2 || APP == 9 || APP == 12
#define MASK (255u << 12)
#elif APP == 10
#define MASK (3u << 12)
#elif APP == 8
#define MASK (15u << 12)
#else
#define MASK (31u << 12)
#endif
#ifdef HOST
word reference_step(word pins) {
    static word a, b, c, previous;
#else
__attribute__((noreturn)) void _start(void) {
    word a=0,b=0,c=0,previous=0;
    __asm__ volatile ("mv x21, zero\n mv x24, %0" :: "r"(MASK));
    for (;;) {
        word pins;
        __asm__ volatile ("mv x20, zero\n mv %0, x21" : "=r"(pins));
#endif
    word y=0;
#if APP == 1
    // Three contacts vote on a trip request.
    word votes=(pins&1)+((pins>>1)&1)+((pins>>2)&1);
    y=votes>=2;
#elif APP == 2
    // Retain a parallel instrument reading on a rising strobe.
    if ((pins&1) && !(previous&1)) a=(pins>>2)&255;
    previous=pins;
    y=a;
#elif APP == 3
    // Alarm on four consecutive high samples, clear on the first low.
    a=((a<<1)|(pins&1))&15;
    y=a==15;
#elif APP == 4
    // Flag on a programmable slot in a 16-sample scan.
    a=(a+1)%16;
    y=(a==((pins>>1)&15));
#elif APP == 5
    // Independent oscillator running for three of twelve ticks.
    if (++a==12) a=0;
    y=a<3;
#elif APP == 6
    // Retriggerable actuator; read the requested width on a rising edge.
    if ((pins&1) && !(previous&1)) a=(pins>>1)&31;
    else if(a) --a;
    previous=pins;
    y=a!=0;
#elif APP == 7
    // Interlocked motor drive with a programmable duty setting.
    a=(a+1)&31;
    y=(pins&1) && !(pins&2) && a<((pins>>2)&31);
#elif APP == 8
    // Latch the four-bit serial word on every fourth rising clock.
    if ((pins&1) && !(previous&1)) {
        a=((a<<1)|((pins>>1)&1))&15;
        b=(b+1)&3;
        if (!b) c=a;
    }
    previous=pins;
    y=c;
#elif APP == 9
    // Bidirectional position from the sampled quadrature pair.
    if ((pins^previous)&1) {
        if (((pins^(pins>>1))&1)!=0) ++a;
        else --a;
    }
    previous=pins;
    y=a&255;
#elif APP == 10
    // Two status LEDs share a four-bit phase counter.
    a=(a+1)&15;
    y=((a>>2)&1)|((a>>2)&2);
#elif APP == 11
    // Five-bit maximum observed since the latest synchronous clear.
    word sample=(pins>>1)&31;
    if(pins&1) a=0;
    else if(sample>a) a=sample;
    y=a;
#else
    // An eight-bit recursive whitening filter with external mixing.
    word x=pins&255;
    a=((a<<1) ^ ((a&128)?29:0) ^ x)&255;
    y=a;
#endif
    word out=(y<<12)&MASK;
#ifdef HOST
    return out;
}
#else
        __asm__ volatile ("mv x21,%0" :: "r"(out));
    }
}
#endif
