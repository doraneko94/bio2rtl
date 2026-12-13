.text
.option norvc
.global _start
_start:
    li x13,2031616
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x6,x5,1
    beqz x6,stop
    li x7,31
    beq x8,x7,publish
    addi x8,x8,1
    beq x0,x0,publish
stop: andi x6,x5,8
    beqz x6,clear
    mv x9,x8
clear: li x8,0
publish: mv x10,x9
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
