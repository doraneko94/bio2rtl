# Dabao post-initialization check using the allocated FIFO0.
.option norvc
.text
.globl _start
_start:
    addi x1, x0, 0x25a
    addi x16, x1, 0
park:
    jal x0, park
