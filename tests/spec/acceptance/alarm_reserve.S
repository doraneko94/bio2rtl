.text
.option norvc
.global _start
_start:
    li x13,0x10000
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
sample:
    mv x20,x0
    mv x5,x21
    andi x9,x5,128
    bnez x9,acknowledge
    andi x9,x5,3
    xori x9,x9,3
    seqz x9,x9
    or x8,x8,x9
    j publish
acknowledge:
    li x8,0
publish:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    j sample
