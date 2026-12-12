.text
.option norvc
.global _start
_start:
    li x13,65536
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    srli x7,x5,1
    andi x7,x7,1
    slli x8,x8,1
    or x8,x8,x7
    andi x8,x8,127
    bnez x8,hi
    li x9,0
    j publish
hi: li x7,127
    bne x8,x7,publish
    li x9,1
publish: mv x10,x9
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
