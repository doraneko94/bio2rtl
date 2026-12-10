    .option norvc
    .text
    .globl _start
_start:
    mv x3,x16
    addi x3,x3,1
    mv x17,x3
    beq x0,x0,_start
