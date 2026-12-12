.text
.global _start
_start:
    lui x10,0x30
    mv x26,x10
    mv x21,x0
    mv x25,x10
loop:
    mv x20,x0
    mv x5,x21
    andi x6,x5,3
    slli x6,x6,16
    mv x21,x6
    srli x7,x5,2
    andi x7,x7,3
    slli x7,x7,16
    mv x25,x10
    mv x24,x7
    j loop
