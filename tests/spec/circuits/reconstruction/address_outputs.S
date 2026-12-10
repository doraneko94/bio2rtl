# Two address pairs select two independent low outputs among eight.
# Bit eight publishes equal inputs from the second pair.
.text
.globl _start
_start:
    li x21,0
    lui x24,0x1ff0
loop:
    li x20,0
    mv x5,x21
    srli x12,x5,2
    andi x6,x5,1
    srli x7,x5,1
    andi x7,x7,1
    xori x8,x6,1
    xori x9,x7,1
    or x10,x6,x7
    or x11,x8,x7
    slli x11,x11,1
    or x10,x10,x11
    or x11,x6,x9
    slli x11,x11,2
    or x10,x10,x11
    or x11,x8,x9
    slli x11,x11,3
    or x10,x10,x11
    mv x13,x10
    andi x6,x12,1
    srli x7,x12,1
    andi x7,x7,1
    xori x8,x6,1
    xori x9,x7,1
    or x10,x6,x7
    or x11,x8,x7
    slli x11,x11,1
    or x10,x10,x11
    or x11,x6,x9
    slli x11,x11,2
    or x10,x10,x11
    or x11,x8,x9
    slli x11,x11,3
    or x10,x10,x11
    slli x10,x10,4
    or x13,x13,x10
    xor x11,x8,x7
    slli x11,x11,8
    or x13,x13,x11
    slli x13,x13,16
    mv x21,x13
    j loop
