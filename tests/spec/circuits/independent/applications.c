// Each application performs one update per requested BIO quantum.
// Compile the same application as a native oracle with HOST defined.
typedef unsigned word;
#if APP == 1
#define WIDTH 6
#elif APP == 2 || APP == 5 || APP == 8 || APP == 12
#define WIDTH 1
#elif APP == 3 || APP == 4 || APP == 7 || APP == 11
#define WIDTH 8
#elif APP == 6
#define WIDTH 5
#elif APP == 9
#define WIDTH 2
#else
#define WIDTH 4
#endif
#define MASK (((1u << WIDTH)-1) << 16)
#ifdef HOST
word reference_step(word pins) {
    static word a,b,prior;
#else
__attribute__((noreturn)) void _start(void) {
    word a=0,b=0,prior=0;
    __asm__ volatile("mv x21,zero\n mv x24,%0"::"r"(MASK));
    for (;;) {
        word pins;
        __asm__ volatile("mv x20,zero\n mv %0,x21":"=r"(pins));
#endif
    word y;
#if APP == 1
    // Read a six-contact instrument when its active strobe returns low.
    if ((prior & 1) && !(pins & 1)) a=(pins>>3)&63;
    prior=pins;
    y=a;
#elif APP == 2
    // A level alarm latches above the upper limit and releases below the lower one.
    word v=pins&63;
    if (v>=48) a=1;
    else if (v<=17) a=0;
    y=a;
#elif APP == 3
    // Adjacent-difference magnitude, saturated to one unsigned byte by construction.
    word v=pins&255;
    y=v>prior ? v-prior : prior-v;
    prior=v;
#elif APP == 4
    // A low gate freezes a serial history; newest bits enter at the MSB.
    if(pins&1) a=(a>>1)|((pins&2)<<6);
    y=a;
#elif APP == 5
    // A quorum lamp for four contacts. Three healthy channels permit operation.
    word n=(pins&1)+((pins>>1)&1)+((pins>>2)&1)+((pins>>3)&1);
    y=n>=3;
#elif APP == 6
    // Inventory with saturating bidirectional commands. Conflicting commands hold.
    switch(pins&3) {
      case 1: if(a!=31) ++a; break;
      case 2: if(a) --a; break;
    }
    y=a;
#elif APP == 7
    // A byte-wide bus with two independent active-high nibble load strobes.
    if(pins&(1u<<8)) a=pins&15;
    if(pins&(1u<<9)) b=(pins>>4)&15;
    y=a|(b<<4);
#elif APP == 8
    // Block transfers unless a live limit exceeds a free-running six-bit phase.
    a=(a+1)&63;
    y=(pins&64) && a<(pins&63);
#elif APP == 9
    // Raise an error on an illegal two-contact transition; separately report direction.
    word now=pins&3;
    word changed=now^prior;
    if(changed==3) a=1;
    if(pins&4) a=0;
    y=(a<<1)|((changed==1)&&((now&1)!=(now>>1)));
    prior=now;
#elif APP == 10
    // Decode a four-track Gray angle sensor directly to its binary reading.
    word code=pins&15;
    code ^= code>>2;
    y=code^(code>>1);
#elif APP == 11
    // Receive serial data on rising clocks and publish each eight-bit frame.
    if((pins&1) && !(prior&1)) {
        a=(a>>1)|((pins&2)<<6);
        b=(b+1)&7;
    }
    prior=pins;
    // The completion phase exposes the live word; other phases drive zero.
    y=b==0 ? a : 0;
#elif APP == 12
    // Consecutive samples above a live limit build confidence. A low input
    // restarts qualification; a mode bit chooses a short or long window.
    if ((pins&15)>((pins>>4)&15)) {
        if(a<15) ++a;
    } else a=0;
    y=a>=((pins&256)?11:4);
#endif
    word value=(y<<16)&MASK;
#ifdef HOST
    return value;
}
#else
        __asm__ volatile("mv x21,%0"::"r"(value));
    }
}
#endif
