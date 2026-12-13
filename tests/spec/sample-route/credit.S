.text
.option norvc
.global _start
_start:
    li x13,4128768
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
sample:
    mv x20,x0
    mv x5,x21
    andi x10,x5,128
    beqz x10,consume
    li x8,45
    beq x0,x0,publish
consume:
    andi x10,x5,64
    beqz x10,publish
    beqz x8,publish
    addi x8,x8,-1
publish:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
