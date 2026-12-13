.text
.option norvc
.global _start
_start:
    lui x13,0x10
    mv x26,x13
    mv x21,x0
    mv x24,x13
    mv x7,x0
    mv x8,x0
tick:
    mv x20,x0
    mv x5,x21
    andi x5,x5,1
    beq x5,x0,remember
    bne x7,x0,remember
    mv x6,x21
    srli x6,x6,1
    andi x6,x6,1
    xor x8,x8,x6
    slli x9,x8,16
    mv x21,x9
remember:
    mv x7,x5
    beq x0,x0,tick
