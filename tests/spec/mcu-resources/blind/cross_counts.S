.text
.option norvc
.global _start
_start:
    li x13,8323072
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x7,0
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    xori x6,x9,-1
    and x6,x6,x5
    srli x6,x6,1
    andi x6,x6,1
    add x7,x7,x6
    andi x7,x7,7
    xori x6,x5,-1
    and x6,x6,x9
    andi x6,x6,1
    beqz x6,publish
    andi x6,x5,4
    beqz x6,publish
    addi x8,x8,3
    andi x8,x8,15
publish:
    slli x10,x8,3
    or x10,x10,x7
    mv x9,x5
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
