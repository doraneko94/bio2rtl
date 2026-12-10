# An intermediate contains the same sampled bus twice, across an add/sub pair.
.text
.globl _start
_start:
    addi x4,x0,0
    addi x21,x0,0
    lui x24,0xff0
1:  addi x20,x0,0
    addi x5,x21,0
    andi x6,x5,255
    add x7,x5,x4
    sub x7,x7,x5
    add x7,x7,x6
    addi x7,x7,1
    srli x4,x7,1
    slli x8,x4,16
    addi x21,x8,0
    jal x0,1b
