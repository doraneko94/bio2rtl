.text
.option norvc
.global _start
_start:
    li x15,65536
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
    andi x12,x5,512
    bnez x12,clear
    andi x12,x7,256
    beqz x12,show
    slli x12,x5,24
    srai x12,x12,24
    slti x13,x12,24
    beqz x13,set
    slti x13,x12,-31
    beqz x13,show
clear:
    li x8,0
    beq x0,x0,show
set:
    li x8,1
show:
    mv x12,x8
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
