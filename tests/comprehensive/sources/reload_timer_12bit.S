.text
.option norvc
.global _start
_start:
    li x15,536805376
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,0
    li x14,4095
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    srli x12,x5,13
    andi x12,x12,1
    bnez x12,clear
    srli x12,x7,12
    andi x12,x12,1
    beqz x12,show
    addi x8,x8,1
    and x8,x8,x14
    bnez x8,show
    and x8,x5,x14
    beq x0,x0,show
clear:
    li x8,0
show:
    xor x12,x8,x14
    seqz x12,x12
    slli x12,x12,12
    or x12,x12,x8
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
