.text
.option norvc
.global _start
_start:
    li x15,4290772992
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,0
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    srli x12,x5,21
    andi x12,x12,1
    bnez x12,clear
    srli x12,x7,20
    andi x12,x12,1
    beqz x12,show
    srli x13,x5,10
    andi x13,x13,1023
    bltu x8,x13,increase
    andi x8,x5,1023
    beq x0,x0,show
increase:
    addi x8,x8,1
    beq x0,x0,show
clear:
    li x8,0
show:
    mv x12,x8
publish:
    slli x12,x12,22
    mv x21,x12
    beq x0,x0,sample
