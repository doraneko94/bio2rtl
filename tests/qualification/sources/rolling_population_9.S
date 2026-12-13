.text
.option norvc
.global _start
_start:
    li x15,2031616
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,0
    li x9,0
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
    andi x10,x5,1
    srli x11,x8,8
    add x9,x9,x10
    sub x9,x9,x11
    slli x8,x8,1
    or x8,x8,x10
    andi x8,x8,511
    beq x0,x0,show
clear:
    li x8,0
    li x9,0
show:
    sltiu x12,x9,5
    xori x12,x12,1
    slli x12,x12,4
    or x12,x12,x9
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
