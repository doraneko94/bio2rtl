.text
.option norvc
.global _start
_start:
    li x15,536805376
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x2,0
    li x3,0
    li x4,4095
    li x6,0
    li x8,0
    li x9,0
    li x10,0
    li x11,0
    li x13,0
sample:
    mv x20,x0
    mv x5,x21
    andi x12,x5,8
    bnez x12,clear
    xor x7,x5,x6
    mv x6,x5
    andi x12,x7,1
    beqz x12,end_a
    andi x12,x5,1
    beqz x12,fall_a
    mv x9,x8
    ori x3,x3,1
    beq x0,x0,end_a
fall_a:
    andi x12,x3,1
    beqz x12,end_a
    andi x3,x3,-2
    sub x11,x8,x9
    and x11,x11,x4
    ori x2,x2,1
end_a:
    andi x12,x7,2
    beqz x12,end_b
    andi x12,x5,2
    beqz x12,fall_b
    mv x10,x8
    ori x3,x3,2
    beq x0,x0,end_b
fall_b:
    andi x12,x3,2
    beqz x12,end_b
    andi x3,x3,-3
    sub x13,x8,x10
    and x13,x13,x4
    ori x2,x2,2
end_b:
    addi x8,x8,1
    and x8,x8,x4
    beq x0,x0,show
clear:
    li x8,0
    li x3,0
    li x2,0
    li x11,0
    li x13,0
    mv x6,x5
show:
    andi x12,x5,4
    bnez x12,show_b
    andi x12,x2,1
    slli x12,x12,12
    or x12,x12,x11
    beq x0,x0,publish
show_b:
    andi x12,x2,2
    slli x12,x12,11
    or x12,x12,x13
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
