.text
.option norvc
.global _start
_start:
    li x13,0xffff0000
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x5,x5,255
    add x8,x8,x5
    xor x9,x9,x5
    .rept 63
    srli x10,x8,7
    add x8,x8,x10
    addi x8,x8,3
    slli x11,x9,3
    xor x9,x9,x11
    xori x9,x9,11
    .endr
    srli x11,x9,8
    xor x10,x8,x11
    slli x10,x10,16
    mv x21,x10
    beq x0,x0,sample
