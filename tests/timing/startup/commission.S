.text
.global _start
_start:
    lui x10,0xf0
    mv x26,x10
    li x8,2
    li x9,1
    slli x7,x8,16
    mv x21,x7
    mv x24,x10
loop:
    mv x20,x0
    mv x5,x21
    beq x9,x0,normal
    andi x8,x5,7
    ori x8,x8,8
    mv x9,x0
    j output
normal:
    nop
    andi x6,x5,8
    beq x6,x0,output
    addi x8,x8,1
    andi x8,x8,15
output:
    slli x7,x8,16
    mv x21,x7
    j loop
