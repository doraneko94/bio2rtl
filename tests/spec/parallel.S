.option norvc
.text
.globl _start
_start:
    li x3, 0
    li x4, 0
    li x5, 0
    li x6, 0
    li x21, 0
    li x10, 0x1ff00
    mv x24, x10
tick:
    li x20, 0
    mv x7, x21
    not x8, x7
    and x8, x8, x3
    andi x3, x7, 3
    andi x9, x8, 1
    add x4, x4, x9
    andi x4, x4, 15
    srli x9, x8, 1
    andi x9, x9, 1
    add x5, x5, x9
    andi x5, x5, 15
    xori x6, x6, 1
    slli x8, x4, 8
    slli x9, x5, 12
    or x8, x8, x9
    slli x9, x6, 16
    or x8, x8, x9
    mv x21, x8
    beq x0, x0, tick
