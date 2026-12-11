.text
.option norvc
.global _start
_start:
    li x13,65536
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x7,0
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x5,x5,255
    beq x5,x7,unchanged
    addi x8,x0,5
    beq x0,x0,publish
unchanged:
    beq x8,x0,publish
    addi x8,x8,-1
publish:
    mv x7,x5
    sltu x11,x0,x8
done:
    slli x10,x11,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
