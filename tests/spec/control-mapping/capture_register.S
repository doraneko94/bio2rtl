# Evaluation fixture: two rising edges, active-low counter-only clear.
.option norvc
.text
.global _start
_start:
    li x13,0xff0000
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x6,0
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x5,x5,7
    xor x10,x5,x6
    and x10,x10,x5
    mv x6,x5
    andi x11,x5,4
    bnez x11,count
    li x8,0
    beq x0,x0,capture
count:
    andi x11,x10,1
    beqz x11,capture
    addi x8,x8,1
    andi x8,x8,255
capture:
    andi x11,x10,2
    beqz x11,publish
    mv x9,x8
publish:
    slli x12,x9,16
    mv x21,x12
    beq x0,x0,sample
