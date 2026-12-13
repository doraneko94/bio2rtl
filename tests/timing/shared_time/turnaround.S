.text
.global _start
_start:
    lui x10,0xf0
    mv x26,x10
    lui x7,0x50
    mv x21,x7
    mv x24,x7
loop:
    mv x20,x0
    mv x5,x21
    xori x6,x5,9
    slli x6,x6,16
    mv x21,x6
    mv x25,x10
    srli x6,x5,1
    andi x6,x6,7
    slli x6,x6,16
    mv x24,x6
    j loop
