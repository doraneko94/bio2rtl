# Standalone RV32I BIO. Run one iteration per released Quantum.
.option norvc
.text
.globl _start
_start:
    li x15,227475462
    mv x26,x15
    mv x25,x15
    li x15,8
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
    sltiu x7,x14,256
    xori x7,x7,1
    andi x6,x14,255
    j publish
reset:
    li x6,0
    li x7,0
publish:
    slli x13,x7,3
    mv x21,x13
    j sample
