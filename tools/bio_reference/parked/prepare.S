# Test-only host preparation, executed identically on each of the four cores.
.option norvc
.text
.globl _start
_start:
    addi x1,x0,-1
    addi x26,x1,0
    addi x25,x1,0
    addi x21,x0,0
1:  jal x0,1b
    nop
