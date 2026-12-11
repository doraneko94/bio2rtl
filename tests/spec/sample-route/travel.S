.text
.option norvc
.global _start
_start:
    li x13,33488896
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
sample:
    mv x20,x0
    mv x5,x21
    andi x10,x5,1
    srli x11,x5,1
    andi x11,x11,1
    add x8,x8,x10
    sub x8,x8,x11
    andi x8,x8,511
publish:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
