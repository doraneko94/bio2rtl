.text
.option norvc
.global _start
_start:
    li x15,33488896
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
    srli x12,x5,13
    andi x12,x12,1
    bnez x12,clear
    andi x12,x7,512
    beqz x12,show
    andi x12,x5,256
    beqz x12,accumulate
    srli x12,x8,24
    slli x9,x9,8
    or x9,x9,x12
    slli x8,x8,8
    andi x12,x5,255
    or x8,x8,x12
    beq x0,x0,show
accumulate:
    slli x12,x5,24
    srai x12,x12,24
    blt x12,x0,negative
    add x8,x8,x12
    sltu x13,x8,x12
    add x9,x9,x13
    beq x0,x0,show
negative:
    neg x12,x12
    sltu x13,x8,x12
    sub x8,x8,x12
    sub x9,x9,x13
    beq x0,x0,show
clear:
    li x8,0
    li x9,0
show:
    srli x13,x5,10
    andi x13,x13,7
    sltiu x12,x13,4
    beqz x12,high
    mv x12,x8
    beq x0,x0,extract
high:
    mv x12,x9
extract:
    slli x13,x13,3
    srl x12,x12,x13
    andi x12,x12,255
    srli x13,x9,31
    slli x13,x13,8
    or x12,x12,x13
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
