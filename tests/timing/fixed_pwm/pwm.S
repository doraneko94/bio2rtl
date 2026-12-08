    .option norvc
    .text
    .globl _start
_start:
    lui x6, 0x40       # GPIO18
    addi x24, x6, 0    # enable output, initially Low
    addi x20, x0, 0    # allow direction to settle at a quantum boundary
cycle:
    addi x20, x0, 0
    addi x22, x6, 0    # set GPIO18
    addi x20, x0, 0
    addi x23, x0, 0    # clear outputs (only GPIO18 is enabled)
    addi x20, x0, 0
    addi x20, x0, 0
    jal x0, cycle
