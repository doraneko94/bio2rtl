.text
.option norvc
.global _start
_start:
    li x15,2031616
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x9,0
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    andi x12,x5,32
    bnez x12,clear
    andi x12,x7,16
    beqz x12,show
    sltiu x10,x9,15
    addi x11,x9,1
    bnez x10,keep_increment
    andi x11,x5,15
keep_increment:
    mv x9,x11
    beq x0,x0,show
clear:
    li x9,0
show:
    xori x12,x9,15
    seqz x12,x12
    slli x12,x12,4
    or x12,x12,x9
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
