.text
.option norvc
.global _start
_start:
    li x15,16711680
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
    andi x12,x5,4
    bnez x12,clear
    andi x12,x7,2
    beqz x12,show
    andi x8,x5,1
    beq x0,x0,show
clear:
    li x8,0
show:
    sub x12,x0,x8
    andi x12,x12,15
    xori x12,x12,204
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
