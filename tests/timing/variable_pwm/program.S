    .option norvc
    .text
    .globl _start
_start:
    li x3,0                   # phase
    li x4,0                   # active last phase
    li x5,0                   # active high width
    li x21,0
    li x6,1
    slli x6,x6,12
    slli x6,x6,12
    mv x24,x6
sample:
    li x20,0
    mv x7,x21
    sltiu x8,x3,1
    sub x8,x0,x8              # load both fields at phase zero
    xor x9,x7,x4
    andi x9,x9,255
    and x9,x9,x8
    xor x4,x4,x9
    srli x10,x7,8
    andi x10,x10,511
    xor x9,x10,x5
    and x9,x9,x8
    xor x5,x5,x9
    sltu x6,x3,x5
    slli x6,x6,12
    slli x6,x6,12
    mv x21,x6
    sltu x8,x3,x4
    sub x8,x0,x8
    addi x3,x3,1
    and x3,x3,x8              # wrap at the active period
    beq x0,x0,sample
