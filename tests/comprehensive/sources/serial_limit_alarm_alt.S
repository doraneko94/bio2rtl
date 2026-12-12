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
    li x10,0
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    srli x13,x5,5
    andi x13,x13,255
    sltu x14,x9,x13
    andi x12,x5,16
    bnez x12,clear
    andi x12,x7,8
    beqz x12,commit
    mv x10,x14
    beq x0,x0,commit
clear:
    li x10,0
commit:
    andi x12,x7,4
    beqz x12,receive
    mv x9,x8
receive:
    andi x12,x7,2
    beqz x12,show
    add x8,x8,x8
    andi x12,x5,1
    add x8,x8,x12
    andi x8,x8,255
show:
    mv x12,x10
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
