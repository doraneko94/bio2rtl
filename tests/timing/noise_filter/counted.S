    .option norvc
    .text
    .globl _start
_start:
    lui x10, 0x10         # Input and output masks
    lui x11, 0x40
    addi x12, x0, 8
    slli x12, x12, 1      # Sixteen consecutive samples
    addi x5, x0, 0        # Number of consecutive disagreements
    addi x4, x0, 0        # Most recently accepted level
    addi x24, x11, 0
sample:
    addi x20, x0, 0
    and x7, x21, x10
    sltu x7, x0, x7
    beq x7, x4, restart
    addi x5, x5, 1
    bne x5, x12, sample
    addi x4, x7, 0
    beq x4, x0, clear
    addi x22, x11, 0
    jal x0, restart
clear:
    addi x23, x0, 0
restart:
    addi x5, x0, 0
    jal x0, sample
