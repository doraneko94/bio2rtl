# A mask-poor, straight-line mixing datapath. Only the external buses are
# masked. The input is sampled once, and all rounds use the retained old word.
.section .text
.globl _start
_start:
    lui x3,0xff000
    addi x21,x0,0
    addi x24,x3,0
    addi x4,x0,0
1:  addi x20,x0,0
    addi x5,x21,0
    andi x5,x5,255
    xor x4,x4,x5
    .rept 24
    slli x6,x4,5
    add x4,x6,x4
    srli x7,x4,11
    xor x4,x4,x7
    .endr
    slli x6,x4,24
    addi x21,x6,0
    jal x0,1b
