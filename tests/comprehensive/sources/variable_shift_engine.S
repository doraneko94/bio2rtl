.text
.option norvc
.global _start
_start:
    li x15,4278190080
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
    srli x13,x5,8
    andi x13,x13,255
    srli x12,x5,16
    andi x12,x12,3
    beqz x12,append
    addi x12,x12,-1
    beqz x12,logical
    addi x12,x12,-1
    beqz x12,arithmetic
    neg x12,x13
    srl x12,x8,x12
    sll x8,x8,x13
    or x8,x8,x12
    beq x0,x0,show
logical:
    srl x8,x8,x13
    beq x0,x0,show
arithmetic:
    sra x8,x8,x13
    beq x0,x0,show
append:
    slli x8,x8,8
    andi x12,x5,255
    or x8,x8,x12
    beq x0,x0,show
clear:
    li x8,0
show:
    srli x13,x5,18
    andi x13,x13,3
    slli x13,x13,3
    srl x12,x8,x13
publish:
    slli x12,x12,24
    mv x21,x12
    beq x0,x0,sample
