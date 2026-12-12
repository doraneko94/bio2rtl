.text
.option norvc
.global _start
_start:
    li x15,4294901760
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,65535
    li x9,0
    li x10,65535
    li x11,4129
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    andi x12,x5,4
    bnez x12,frame
    andi x12,x7,2
    beqz x12,capture
    srli x13,x8,15
    xor x13,x13,x5
    andi x13,x13,1
    slli x8,x8,1
    and x8,x8,x10
    beqz x13,capture
    xor x8,x8,x11
    beq x0,x0,capture
frame:
    mv x8,x10
capture:
    andi x12,x7,8
    beqz x12,show
    mv x9,x8
show:
    mv x12,x9
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
