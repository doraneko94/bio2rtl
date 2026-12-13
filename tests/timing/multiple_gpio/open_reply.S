.text
.option norvc
.global _start
_start:
    lui x13,0x10
    mv x26,x13
    mv x21,x0
idle:
    mv x20,x0
    mv x5,x21
    andi x5,x5,1
    beq x5,x0,idle
    mv x24,x13
hold:
    mv x20,x0
    mv x6,x21
    andi x6,x6,2
    beq x6,x0,hold
    mv x25,x13
    beq x0,x0,idle
