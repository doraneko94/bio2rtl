.text
.option norvc
.global _start
_start:
    lui x13,0x10
    mv x26,x13
    mv x21,x0
    mv x24,x13
    mv x7,x0
cycle:
    mv x20,x0
    xori x7,x7,1
    beq x7,x0,cycle
    mv x5,x21
    andi x5,x5,1
    mv x6,x21
    srli x6,x6,1
    xor x5,x5,x6
    andi x5,x5,1
    slli x5,x5,16
    mv x21,x5
    beq x0,x0,cycle
