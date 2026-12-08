.option norvc
.global _start
_start:
.irp r,1,2,3,4,5,6,7,8,9,10,11,12,13
    li x\r,0
.endr
    li x21,0
    li x15,0xffe00000
    mv x24,x15
sample:
    li x20,0
    mv x14,x21
    andi x15,x14,256
    beq x15,x0,read
    slli x12,x12,8
    andi x15,x14,255
    or x12,x12,x15
read:
    beq x10,x0,idle
    li x15,1
    beq x15,x10,waiting
    andi x15,x14,1024
    bne x15,x0,append
    li x10,0
    beq x0,x0,append
idle:
    andi x15,x14,1024
    beq x15,x0,append
    bne x9,x0,pop
    srli x11,x14,11
    andi x11,x11,255
    li x10,1
    beq x0,x0,append
waiting:
    bne x9,x0,pop
    beq x11,x0,expired
    addi x11,x11,-1
    andi x11,x11,255
    beq x0,x0,append
expired:
    li x10,3
    beq x0,x0,append
pop:
    mv x13,x1
    mv x1,x2
    mv x2,x3
    mv x3,x4
    mv x4,x5
    mv x5,x6
    mv x6,x7
    mv x7,x8
    li x8,0
    addi x9,x9,-1
    li x10,2
    li x11,0
append:
    andi x15,x14,512
    beq x15,x0,publish
    mv x15,x9
.irp r,1,2,3,4,5,6,7,8
    beq x15,x0,insert\r
    addi x15,x15,-1
.endr
    beq x0,x0,publish
.irp r,1,2,3,4,5,6,7,8
insert\r:
    mv x\r,x12
    beq x0,x0,inserted
.endr
inserted:
    addi x9,x9,1
publish:
    srli x15,x14,19
    andi x15,x15,3
    slli x15,x15,3
    srl x14,x13,x15
    andi x14,x14,255
    slli x14,x14,24
    srli x15,x10,1
    slli x15,x15,22
    or x14,x14,x15
    sltiu x15,x10,3
    xori x15,x15,1
    slli x15,x15,23
    or x14,x14,x15
    sltiu x15,x9,8
    xori x15,x15,1
    slli x15,x15,21
    or x14,x14,x15
    mv x21,x14
    beq x0,x0,sample
