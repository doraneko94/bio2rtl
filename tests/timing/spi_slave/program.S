    .option norvc
    .text
    .globl _start
_start:
    li x3,0                # selected
    li x4,0                # previous SCLK
    li x5,0                # transmit shift register
    li x6,0                # receive shift register
    li x7,0                # accepted bits
    li x8,0                # last complete byte
    li x21,0
    li x10,0x02ff0000
    mv x24,x10
    li x12,0x01000000      # MISO output enable
sample:
    addi x20,x0,0
    mv x9,x21
    andi x10,x9,1
    bne x10,x0,release_bus
    bne x3,x0,selected
    li x3,1
    li x7,0
    li x6,0
    srli x5,x9,8
    andi x5,x5,255
    mv x24,x12
    beq x0,x0,publish
selected:
    andi x10,x9,2
    beq x10,x4,publish
    li x11,8
    beq x7,x11,publish
    beq x10,x0,fall
    srli x10,x9,2
    andi x10,x10,1
    slli x6,x6,1
    or x6,x6,x10
    andi x6,x6,255
    addi x7,x7,1
    bne x7,x11,publish
    mv x8,x6
    beq x0,x0,publish
fall:
    slli x5,x5,1
    andi x5,x5,255
    beq x0,x0,publish
release_bus:
    li x3,0
    li x7,0
    mv x25,x12
publish:
    andi x4,x9,2
    srli x10,x5,7
    and x10,x10,x3
    sltiu x11,x7,8
    xori x11,x11,1
    slli x11,x11,1
    or x10,x10,x11
    slli x10,x10,24
    slli x11,x8,16
    or x10,x10,x11
    mv x21,x10
    beq x0,x0,sample
