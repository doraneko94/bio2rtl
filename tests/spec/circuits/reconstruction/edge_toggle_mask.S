# On a rising edge accumulate a masked phase. On a falling edge expose its
# middle bit on a separately selected output. Physical levels are sampled.
.text
.globl _start
_start:
    lui x6, 0x2
    lui x7, 0x100
    srli x7, x7, 1
    xori x11, x7, -1
    li x8, 0
    li x9, 1
    mv x24, x7
poll:
    mv x5, x21
    and x5, x5, x6
    beq x5, x8, poll
    mv x8, x5
    beqz x5, publish
    addi x9, x9, 3
    andi x9, x9, 7
    j poll
publish:
    andi x10, x9, 2
    beqz x10, low
    mv x22, x7
    j poll
low:
    mv x23, x11
    j poll
