# Standalone RV32I BIO. Run one iteration per released Quantum.
.option norvc
.text
.globl _start
_start:
    li x15,6158
    mv x26,x15
    mv x25,x15
    li x15,65536
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x9,2048
    li x6,0
    li x7,0
    li x5,0
sample:
    mv x20,x0
    mv x15,x21
    not x8,x9
    and x8,x8,x15
    mv x9,x15
    # Transmit/load from the last committed byte before accepting a new one.
    srli x13,x15,11
    andi x13,x13,1
    bnez x13,tx_edge
    mv x5,x7
    j commit
tx_edge:
    srli x13,x8,12
    andi x13,x13,1
    beqz x13,commit
    slli x5,x5,1
    andi x5,x5,255
commit:
    andi x13,x8,8
    beqz x13,receive
    mv x7,x6
receive:
    andi x13,x8,4
    beqz x13,publish
    slli x6,x6,1
    srli x13,x15,1
    andi x13,x13,1
    or x6,x6,x13
    andi x6,x6,255
publish:
    srli x13,x5,7
    slli x13,x13,16
    mv x21,x13
    j sample
