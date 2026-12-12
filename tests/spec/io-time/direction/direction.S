# GPIO0 is output enable. GPIO1 supplies DATA18. Enabled DATA19 is always low.
# The staged bank changes during the loop. Only the snapped bank is published.
.section .text
.globl _start
_start:
    lui x10,0xc0
    mv x25,x10
    mv x21,x0
sample:
    mv x20,x0
    mv x5,x21
    andi x6,x5,1
    neg x6,x6
    and x6,x6,x10
    mv x25,x10
    mv x24,x6
    andi x8,x5,2
    slli x8,x8,8
    slli x8,x8,8
    slli x8,x8,1
    mv x21,x8
    j sample
