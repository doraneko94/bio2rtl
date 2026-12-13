.text
.option norvc
.global _start
_start:
    li x15,4294901760
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x12,x5,512
    bnez x12,clear
    slli x12,x5,28
    srai x12,x12,28
    li x13,-3
    bge x12,x13,lower_0
    mv x12,x13
lower_0:
    li x13,5
    bge x13,x12,clipped_0
    mv x12,x13
clipped_0:
    add x8,x8,x12
    andi x13,x5,256
    beqz x13,plus_0
    sub x8,x8,x12
    sub x8,x8,x12
plus_0:
    .rept 91
    srai x12,x8,3
    xor x8,x8,x12
    slli x12,x8,2
    add x8,x8,x12
    addi x8,x8,11
    .endr
    slli x12,x5,24
    srai x12,x12,28
    li x13,-3
    bge x12,x13,lower_1
    mv x12,x13
lower_1:
    li x13,5
    bge x13,x12,clipped_1
    mv x12,x13
clipped_1:
    add x9,x9,x12
    andi x13,x5,256
    beqz x13,plus_1
    sub x9,x9,x12
    sub x9,x9,x12
plus_1:
    .rept 91
    srai x12,x9,3
    xor x9,x9,x12
    slli x12,x9,2
    add x9,x9,x12
    addi x9,x9,17
    .endr
    beq x0,x0,show
clear:
    li x8,0
    li x9,0
show:
    srai x12,x8,9
    srai x13,x9,9
    andi x12,x12,255
    andi x13,x13,255
    slli x13,x13,8
    or x12,x12,x13
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
