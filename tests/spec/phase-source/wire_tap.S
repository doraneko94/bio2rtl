.text
.option norvc
.global _start
_start:
    li x13,983040
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x6,x5,1
    beqz x6,advance
    mv x9,x8
advance: andi x6,x5,8
    beqz x6,publish
    srli x7,x5,2
    andi x7,x7,1
    slli x8,x8,1
    or x8,x8,x7
    andi x8,x8,15
publish: mv x10,x9
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
