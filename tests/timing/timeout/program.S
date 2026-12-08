    .option norvc
    .text
    .globl _start
_start:
    li x3,0                   # status: idle, busy, ack, ack+timeout
    li x4,0                   # remaining samples minus one
    li x21,0
    li x6,7
    slli x6,x6,24
    mv x24,x6
sample:
    li x20,0
    mv x7,x21
    beq x3,x0,idle
    li x8,1
    bne x3,x8,responding
    andi x9,x7,2
    bne x9,x0,success
    beq x4,x0,expired
    addi x4,x4,-1
    andi x4,x4,255
    beq x0,x0,publish
success:
    li x3,2
    li x4,0
    beq x0,x0,publish
expired:
    li x3,6
    beq x0,x0,publish
responding:
    andi x8,x7,1
    bne x8,x0,publish
    li x3,0
    beq x0,x0,publish
idle:
    andi x8,x7,1
    beq x8,x0,publish
    li x3,1
    srli x4,x7,8
    andi x4,x4,255
publish:
    slli x6,x3,24
    mv x21,x6
    beq x0,x0,sample
