# One input snapshot per quantum. Use old LEVEL for the tick, old RX for latch.
.option norvc
.text
.globl _start
_start:
    li x5,6158
    mv x26,x5
    mv x25,x5
    li x5,65536
    mv x26,x5
    mv x21,x0
    mv x24,x5
    li x6,0
    li x15,0                 # RX
    li x14,0                 # LEVEL
    li x8,0                # residue
    li x11,0                # held output
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    srli x12,x5,11
    andi x12,x12,1
    beqz x12,clear
    srli x12,x7,12
    andi x12,x12,1
    beqz x12,latch
    add x12,x8,x14
    andi x8,x12,255
    sltu x11,x8,x14
    j latch
clear:
    li x8,0
    li x11,0
latch:
    andi x12,x7,8
    beqz x12,receive
    mv x14,x15
receive:
    andi x12,x7,4
    beqz x12,publish
    add x15,x15,x15
    srli x12,x5,1
    andi x12,x12,1
    or x15,x15,x12
    andi x15,x15,255
publish:
    slli x12,x11,16
    mv x21,x12
    j sample
