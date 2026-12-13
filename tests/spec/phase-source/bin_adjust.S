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
    andi x6,x5,8
    bnez x6,cal
    srli x7,x5,2
    andi x7,x7,1
    andi x6,x5,1
    add x8,x8,x7
    sub x8,x8,x6
    andi x8,x8,31
    j publish
cal: li x8,21
publish: mv x10,x8
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
