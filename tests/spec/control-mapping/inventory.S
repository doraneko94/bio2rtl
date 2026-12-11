.text
.option norvc
.global _start
_start:
    li x13,8323072
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
    li x11,0
sample:
    mv x20,x0
    mv x5,x21
    andi x6,x5,4
    bnez x6,cal
    andi x6,x5,1
    srli x7,x5,1
    andi x7,x7,1
    sub x6,x6,x7
    add x8,x6,x8
    andi x8,x8,127
    j pub
    cal: li x8,37
    pub: mv x10,x8
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
