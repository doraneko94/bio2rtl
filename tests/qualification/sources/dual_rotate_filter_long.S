.text
.option norvc
.global _start
_start:
    li x15,4294901760
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x12,x5,512
    bnez x12,clear
    slli x10,x5,28
    srai x10,x10,28
    slli x11,x5,24
    srai x11,x11,28
    andi x12,x5,256
    beqz x12,mix
    neg x10,x10
    neg x11,x11
mix:
    add x8,x8,x10
    add x9,x9,x11
.rept 48
    slli x10,x8,5
    srli x11,x8,27
    or x10,x10,x11
    srai x11,x8,7
    xor x10,x10,x11
    slli x8,x8,1
    add x8,x8,x10
    addi x8,x8,17
.endr
.rept 48
    slli x10,x9,5
    srli x11,x9,27
    or x10,x10,x11
    srai x11,x9,7
    xor x10,x10,x11
    slli x9,x9,1
    add x9,x9,x10
    addi x9,x9,29
.endr
    beq x0,x0,show
clear:
    li x8,0
    li x9,0
show:
    srli x12,x8,11
    andi x12,x12,255
    srli x13,x9,11
    andi x13,x13,255
    slli x13,x13,8
    or x12,x12,x13
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
