# The event requires an old high level and two present low inputs.
# Fold state availability inside the guard before the last two qualifiers.
.section .text
.globl _start
_start:
    lui x3,0x1f0
    addi x21,x0,0
    addi x24,x3,0
    addi x4,x0,0
    addi x5,x0,0
1:  addi x20,x0,0
    addi x6,x21,0
    andi x7,x6,1
    sltiu x8,x4,31
    and x8,x8,x5
    sltiu x9,x7,1
    and x8,x8,x9
    andi x9,x6,2
    sltiu x9,x9,1
    and x8,x8,x9
    add x4,x4,x8
    addi x5,x7,0
    slli x8,x4,16
    addi x21,x8,0
    jal x0,1b
