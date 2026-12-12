# Standalone RV32I BIO. Run one iteration per released Quantum.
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
    li x6,2048
    li x8,0
    li x9,0
    li x10,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    # Transmit/load from the last committed byte before accepting a new one.
    srli x11,x5,11
    andi x11,x11,1
    bnez x11,tx_edge
    mv x10,x9
    j commit
tx_edge:
    srli x11,x7,12
    andi x11,x11,1
    beqz x11,commit
    slli x10,x10,1
    andi x10,x10,255
commit:
    andi x11,x7,8
    beqz x11,receive
    mv x9,x8
receive:
    andi x11,x7,4
    beqz x11,publish
    slli x8,x8,1
    srli x11,x5,1
    andi x11,x11,1
    or x8,x8,x11
    andi x8,x8,255
publish:
    srli x11,x10,7
    slli x11,x11,16
    mv x21,x11
    j sample
