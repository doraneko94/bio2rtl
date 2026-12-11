.text
.option norvc
.global _start
_start:
    li x13,983040
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
sample:
    mv x20,x0
    mv x5,x21
    andi x10,x5,128
    beqz x10,combine
    li x8,0
combine:
    andi x10,x5,15
    or x8,x8,x10
publish:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
