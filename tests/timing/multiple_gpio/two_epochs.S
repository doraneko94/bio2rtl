.text
.option norvc
.global _start
_start:
    lui x13,0x10
    mv x26,x13
    mv x21,x0
    mv x24,x13
first:
    mv x20,x0
    mv x5,x21
    andi x5,x5,1
    mv x20,x0
    mv x6,x21
    srli x6,x6,1
    xor x6,x5,x6
    andi x6,x6,1
    slli x6,x6,16
    mv x21,x6
    beq x0,x0,first
