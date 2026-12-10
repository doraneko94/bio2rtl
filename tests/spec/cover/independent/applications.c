// The native reference also exposes component signals for scoring.
typedef unsigned word;
#if APP == 1 || APP == 3 || APP == 6 || APP == 8 || APP == 9
#define WIDTH 8
#elif APP == 2 || APP == 11
#define WIDTH 12
#elif APP == 4 || APP == 5
#define WIDTH 5
#else
#define WIDTH 2
#endif
#define MASK (((1u << WIDTH) - 1) << 16)
#ifdef HOST
word probes[4];
#define PROBE(i,v) (probes[i]=(v))
word reference_step(word p) {
    static word a,b,prev;
#else
#define PROBE(i,v) ((void)0)
__attribute__((noreturn)) void _start(void) {
    word a=0,b=0,prev=0;
    __asm__ volatile("mv x21,zero\n mv x24,%0"::"r"(MASK));
    for (;;) {
        word p;
        __asm__ volatile("mv x20,zero\n mv %0,x21":"=r"(p));
#endif
    word y;
#if APP==1
    // Peak pressure within each drain interval.
    word level=p&255, larger=level>a;
    if (p&256) a=0; else if(larger) a=level;
    PROBE(0,larger); PROBE(1,a); y=a;
#elif APP==2
    // SPI-like receiver: keep the live history and expose frame phase.
    word rising=(p&1) && !(prev&1);
    if(rising){ a=((a<<1)|((p>>1)&1))&255; if (++b==12) b=0; }
    prev=p;
    PROBE(0,rising); PROBE(1,a); PROBE(2,b); y=(b<<8)|a;
#elif APP==3
    // Slew-limit an unsigned actuator command, one count per accepted sample.
    word target=p&255, high=a<target, low=target<a;
    if(p&256){ if(high) ++a; else if(low) --a; }
    PROBE(0,high); PROBE(1,low); PROBE(2,a); y=a;
#elif APP==4
    // The last four contact samples plus a persistence alarm.
    a=((a<<1)|(p&1))&15;
    word alarm=a==15;
    PROBE(0,a); PROBE(1,alarm); y=a|(alarm<<4);
#elif APP==5
    // Acknowledge an event tally; simultaneous falling edges lose to acknowledge.
    word fall=(prev&1) && !(p&1);
    if(p&2) a=0; else if(fall && a<31) a++;
    prev=p; PROBE(0,fall); PROBE(1,a); y=a;
#elif APP==6
    // Store offset on a valid calibration command; stream corrected samples.
    word v=p&255, load=((p>>8)&3)==2;
    if(load) a=v;
    word diff=(v-a)&255;
    PROBE(0,load); PROBE(1,a); PROBE(2,diff); y=diff;
#elif APP==7
    // Interlocked phase windows with asymmetric blanking.
    a=(a+1)&31;
    word lo=a<9, hi=a>=13 && a<28;
    PROBE(0,a); PROBE(1,lo); PROBE(2,hi); y=(p&1)?(lo|(hi<<1)):0;
#elif APP==8
    // Integer envelope follower. Its numerator stays below 1024.
    word sum=3*a+(p&255);
    a=(sum+2)>>2;
    PROBE(0,sum); PROBE(1,a); y=a;
#elif APP==9
    // Two credits per insertion, one per dispense. Underflow and overflow hold.
    word add=(p&3)==1 && a<=253, take=(p&3)==2 && a!=0;
    if(add) a+=2; else if(take) --a;
    PROBE(0,add); PROBE(1,take); PROBE(2,a); y=a;
#elif APP==10
    // Decode a two-wire code; a repeated invalid symbol latches an alarm.
    word s=p&3, invalid=s==0 || s==3;
    if(p&4) b=0; else if(invalid && a) b=1;
    a=invalid; PROBE(0,invalid); PROBE(1,b); y=(b<<1)|(s==1);
#elif APP==11
    // Reload both extrema together at the beginning of each acquisition window.
    word v=p&63;
    if(p&64){a=v;b=v;}else{if(v<a)a=v;if(v>b)b=v;}
    PROBE(0,a);PROBE(1,b);y=(b<<6)|a;
#elif APP==12
    // Retriggered warning, inhibited while muted. Expose its last active sample.
    word trigger=(p&3)==3;
    if(trigger) a=7; else if(a) a--;
    word active=a!=0;
    PROBE(0,a); PROBE(1,active); y=(active && !(p&4))|((a==1)<<1);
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
