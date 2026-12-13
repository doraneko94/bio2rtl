.text
.option norvc
.global _start
_start:
    li x15,458752
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,0
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    andi x12,x5,512
    beqz x12,clear
    andi x12,x7,256
    beqz x12,show
    andi x9,x5,15
    srli x10,x5,4
    andi x10,x10,15
    sltu x8,x9,x10
    xor x11,x9,x10
    seqz x11,x11
    slli x11,x11,1
    or x8,x8,x11
    sltu x11,x10,x9
    slli x11,x11,2
    or x8,x8,x11
    beq x0,x0,show
clear:
    li x8,0
show:
    mv x12,x8
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
