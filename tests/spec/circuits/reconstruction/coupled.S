# Two simultaneously sampled, coupled smoothers. Each uses the old other word.
.text
.global _start
_start:
    addi x7,x0,0
    addi x8,x0,0
    addi x21,x0,0
    lui x24,0xff0
loop:
    addi x20,x0,0
    addi x5,x21,0
    andi x5,x5,15
    add x6,x8,x7
    add x6,x6,x5
    add x6,x6,x5
    addi x6,x6,2
    srli x6,x6,2
    add x8,x8,x7
    srli x8,x8,1
    addi x7,x6,0
    slli x9,x8,4
    or x9,x9,x7
    slli x9,x9,16
    addi x21,x9,0
    jal x0,loop
