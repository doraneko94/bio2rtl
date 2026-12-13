.text
.option norvc
.global _start
_start:
    lui x13,0x10
    lui x12,0x20
    or x11,x12,x13
    mv x26,x11
    mv x21,x0
    mv x24,x12
sample:
    mv x20,x0
    mv x5,x21
    andi x5,x5,1
    beq x5,x0,release
    mv x24,x13
    beq x0,x0,sense
release:
    mv x25,x13
sense:
    mv x6,x21
    and x6,x6,x13
    slli x6,x6,1
    mv x21,x6
    beq x0,x0,sample
