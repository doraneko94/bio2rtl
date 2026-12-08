    .option norvc
    .text
    .globl _start
_start:
    li x3,255              # prior error, bias 255
    li x4,255              # integrator, bias 255
    li x21,0
    li x9,-1
    slli x9,x9,10
    slli x9,x9,10
    mv x24,x9
sample:
    li x20,0
    mv x7,x21
    srli x8,x7,8
    srli x8,x8,8
    andi x9,x8,2
    bne x9,x0,clear
    andi x9,x8,1
    beq x9,x0,sample
    andi x8,x7,255
    xori x8,x8,128
    srli x9,x7,8
    andi x9,x9,255
    xori x9,x9,128
    sub x8,x8,x9
    addi x8,x8,255
    andi x8,x8,511          # 9-bit biased difference of the two 8-bit input words
    add x9,x4,x8
    sltiu x10,x9,255
    bne x10,x0,low
    sltiu x10,x9,766
    beq x10,x0,high
    addi x4,x9,-255
    beq x0,x0,output_u
low:
    li x4,0
    beq x0,x0,output_u
high:
    li x4,510
output_u:
    slli x9,x8,1
    add x9,x9,x8
    add x9,x9,x4
    sub x9,x9,x3
    addi x9,x9,-765
    mv x3,x8
    slli x9,x9,10
    slli x9,x9,10
    mv x21,x9
    beq x0,x0,sample
clear:
    li x3,255
    li x4,255
    li x21,0
    beq x0,x0,sample
