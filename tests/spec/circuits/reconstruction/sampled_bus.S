# Read bits 0 and 1. Bit 0 chooses the direction of pad 18; bit 1
# supplies push-pull data on pad 18. Pad 19 can only pull low.
.section .text
.globl _start
_start:
    lui x10,0xc0
    li x21,0
    not x11,x10
    mv x25,x11
loop:
    li x20,0
    mv x5,x21
    andi x6,x5,1
    neg x6,x6
    and x6,x6,x10
    xori x7,x10,-1
    or x7,x7,x6
    mv x25,x7
    mv x24,x6
    andi x8,x5,2
    slli x8,x8,17
    mv x21,x8
    j loop
