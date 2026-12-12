# Standalone RV32I BIO. Run one iteration per released Quantum.
.option norvc
.text
.globl _start
_start:
    li x15,227475462
    mv x26,x15
    mv x25,x15
    li x15,5112
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x9,0
    li x6,0
    li x7,0
    li x5,0
sample:
    mv x20,x0
    mv x15,x21
    not x8,x9
    and x8,x8,x15
    mv x9,x15
    andi x13,x15,4
    beqz x13,reset
    andi x13,x8,2
    beqz x13,publish
    # Gather the parallel input from the exposed Dabao pads.
    srli x13,x15,16
    andi x13,x13,15
    srli x14,x15,19
    andi x14,x14,48
    or x13,x13,x14
    srli x14,x15,20
    andi x14,x14,192
    or x13,x13,x14
    add x14,x6,x13
    sltiu x13,x14,256
    addi x13,x13,-1
    or x6,x14,x13
    andi x6,x6,255
    j publish
reset:
    li x6,0
    li x7,0
publish:
    andi x13,x6,7
    slli x13,x13,3
    andi x14,x6,8
    slli x14,x14,9
    or x13,x13,x14
    andi x14,x6,240
    slli x14,x14,2
    or x13,x13,x14
    mv x21,x13
    j sample
