.text
.option norvc
.global _start
_start:
    li x15,8323072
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
    andi x12,x5,128
    bnez x12,clear
    andi x12,x7,64
    beqz x12,show
    li x13,63
    bne x8,x13,increase
    andi x8,x5,63
    beq x0,x0,show
increase:
    addi x8,x8,1
    beq x0,x0,show
clear:
    li x8,0
show:
    xori x12,x8,63
    seqz x12,x12
    slli x12,x12,6
    or x12,x12,x8
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
