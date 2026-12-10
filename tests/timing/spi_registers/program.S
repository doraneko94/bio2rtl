.option norvc
.text
.globl _start
_start:
.irp r,1,2,3,4,5,6,7,8,9,10
    li x\r,0
.endr
    li x21,0
    li x14,0x01000000
sample:
    li x20,0
    mv x11,x21
    andi x12,x11,1
    bne x12,x0,release_bus
    bne x6,x0,selected
    li x6,1
    li x5,0
    li x8,0
    li x9,0
    li x10,0
    mv x24,x14
    beq x0,x0,publish
release_bus:
    li x6,0
    li x5,0
    li x10,0
    mv x25,x14
    beq x0,x0,publish
selected:
    andi x12,x11,2
    beq x12,x7,publish
    li x13,16
    beq x5,x13,publish
    beq x12,x0,fall
    srli x12,x11,2
    andi x12,x12,1
    slli x8,x8,1
    or x12,x12,x8
    andi x8,x12,127
    addi x5,x5,1
    li x13,8
    bne x5,x13,maybe_write
    mv x9,x12
    beq x0,x0,publish
maybe_write:
    li x13,16
    bne x5,x13,publish
    andi x13,x9,252
    li x15,128
    bne x13,x15,publish
    andi x13,x9,3
.irp r,1,2,3
    beq x13,x0,store\r
    addi x13,x13,-1
.endr
    mv x4,x12
    beq x0,x0,publish
.irp r,1,2,3
store\r:
    mv x\r,x12
    beq x0,x0,publish
.endr
fall:
    li x13,8
    bne x5,x13,shift
    andi x13,x9,252
    bne x13,x0,publish
    andi x13,x9,3
.irp r,1,2,3
    beq x13,x0,load\r
    addi x13,x13,-1
.endr
    mv x10,x4
    beq x0,x0,publish
.irp r,1,2,3
load\r:
    mv x10,x\r
    beq x0,x0,publish
.endr
shift:
    slli x10,x10,1
    andi x10,x10,255
publish:
    andi x7,x11,2
    srli x12,x10,7
    slli x12,x12,24
    mv x21,x12
    beq x0,x0,sample
