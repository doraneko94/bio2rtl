# Standalone RV32I BIO. Run one iteration per released Quantum.
.option norvc
.text
.globl _start
_start:
    li x5,227475462
    mv x26,x5
    mv x25,x5
    li x5,570454072
    mv x26,x5
    mv x21,x0
    mv x24,x5
    li x6,0
    li x8,0
    li x9,0
    li x10,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    andi x11,x5,4
    beqz x11,reset
    andi x11,x7,2
    beqz x11,publish
    # Gather the parallel input from the exposed Dabao pads.
    srli x11,x5,16
    andi x11,x11,15
    srli x12,x5,19
    andi x12,x12,48
    or x11,x11,x12
    srli x12,x5,20
    andi x12,x12,192
    or x11,x11,x12
    add x12,x8,x11
    li x8,255
    bltu x8,x12,publish
    mv x8,x12
    j publish
reset:
    li x8,0
    li x9,0
publish:
    andi x11,x8,7
    slli x11,x11,3
    andi x12,x8,8
    slli x12,x12,9
    or x11,x11,x12
    srli x12,x8,4
    andi x12,x12,1
    slli x12,x12,25
    or x11,x11,x12
    srli x12,x8,5
    andi x12,x12,1
    slli x12,x12,29
    or x11,x11,x12
    srli x12,x8,6
    andi x12,x12,1
    slli x12,x12,13
    or x11,x11,x12
    srli x12,x8,7
    andi x12,x12,1
    slli x12,x12,14
    or x11,x11,x12
    mv x21,x11
    j sample
