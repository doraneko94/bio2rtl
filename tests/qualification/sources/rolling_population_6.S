.text
.option norvc
.global _start
_start:
    li x15,458752
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x10,0
    li x11,0
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    andi x12,x5,4
    bnez x12,clear
    andi x12,x7,2
    beqz x12,show
    andi x13,x5,1
    srli x14,x10,5
    sub x14,x13,x14
    add x11,x14,x11
    slli x10,x10,1
    add x10,x13,x10
    andi x10,x10,63
    beq x0,x0,show
clear:
    li x10,0
    li x11,0
show:
    mv x12,x11
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
