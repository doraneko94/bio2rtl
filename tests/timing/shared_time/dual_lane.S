.text
.global _start
_start:
    lui x10,0xf0
    mv x26,x10
    mv x24,x10
    li x8,1
    li x9,2
loop:
    mv x20,x0
    mv x5,x21
    andi x6,x5,3
    add x8,x8,x6
    andi x8,x8,3
    srli x7,x5,2
    xor x9,x9,x7
    andi x9,x9,3
    slli x7,x9,2
    or x7,x7,x8
    slli x7,x7,16
    mv x21,x7
    j loop
