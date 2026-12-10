    .option norvc
    .text
    .globl _start
    .ifndef input_shift
    .set input_shift, 0
    .endif
    .ifndef samples
    .set samples, 3
    .endif
_start:
    lui x6, 0x10
    slli x6, x6, input_shift
    lui x7, 0x40
    slli x7, x7, input_shift
    addi x9, x0, (1 << samples) - 1
    addi x5, x0, 0
    addi x24, x7, 0
sample:
    addi x20, x0, 0
    and x8, x21, x6
    sltu x8, x0, x8
    slli x5, x5, 1
    or x5, x5, x8
    and x5, x5, x9
    beq x5, x0, clear
    bne x5, x9, sample
    addi x22, x7, 0
    jal x0, sample
clear:
    addi x23, x0, 0
    jal x0, sample
