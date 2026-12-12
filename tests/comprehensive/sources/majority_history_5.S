.text
.option norvc
.global _start
_start:
    li x15,65536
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
    slli x8,x8,1
    andi x12,x5,1
    or x8,x8,x12
    andi x8,x8,31
    mv x13,x8
    li x14,0
    .rept 5
    andi x12,x13,1
    add x14,x14,x12
    srli x13,x13,1
    .endr
    sltiu x9,x14,3
    xori x9,x9,1
    beq x0,x0,show
clear:
    li x8,0
    li x9,0
show:
    mv x12,x9
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
