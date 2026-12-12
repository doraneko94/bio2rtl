# Bit 0 sets OE18 and OE19. Once set these enables persist even when bit 0
# falls: x25 clears (~mask | selected), then x24 sets selected again.
# Bit 1 supplies DATA18; enabled pad 19 drives low.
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
