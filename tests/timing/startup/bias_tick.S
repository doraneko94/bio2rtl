.text
.global _start
_start:
    lui x10,0xf0
    mv x26,x10
    li x8,5
    slli x7,x8,16
    mv x21,x7
    mv x24,x10
loop:
    mv x20,x0
    mv x5,x21
    andi x5,x5,1
    addi x8,x8,3
    add x8,x8,x5
    andi x8,x8,15
    slli x7,x8,16
    mv x21,x7
    j loop
