    .option norvc
    .text
    .globl _start
_start:
    li x3,128               # two most recent samples in offset binary
    li x4,128
    li x21,0
    li x9,1023
    slli x9,x9,8
    slli x9,x9,8
    mv x24,x9
sample:
    li x20,0
    mv x7,x21
    andi x8,x7,512
    bne x8,x0,clear
    andi x8,x7,256
    beq x8,x0,sample
    andi x8,x7,255
    xori x8,x8,128
    slli x9,x3,1
    add x9,x9,x4
    add x9,x9,x8
    xori x9,x9,512          # remove the sum of the three input biases
    mv x4,x3
    mv x3,x8
    slli x9,x9,8
    slli x9,x9,8
    mv x21,x9
    beq x0,x0,sample
clear:
    li x3,128
    li x4,128
    li x21,0
    beq x0,x0,sample
