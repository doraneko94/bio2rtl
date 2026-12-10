    .option norvc
    .text
    .globl _start
_start:
    li x3,0                    # idle / before / first / middle / last / latch / done
    li x4,0                    # remaining GRB bits, left aligned
    li x5,0                    # bits remaining
    li x6,0                    # reset/latch duration
    li x21,0
    li x7,6
    mv x24,x7
sample:
    li x20,0
    mv x8,x21
    li x9,0
    beq x3,x0,idle
    li x10,1
    beq x3,x10,guard
    li x10,2
    beq x3,x10,mid
    li x10,3
    beq x3,x10,low_bit
    li x10,4
    beq x3,x10,advance_bit
    li x10,5
    beq x3,x10,guard
    andi x10,x8,1
    bne x10,x0,ack
    li x3,0
    beq x0,x0,publish
idle:
    andi x10,x8,1
    beq x10,x0,publish
    andi x4,x8,-256
    li x5,24
    li x6,808
    li x3,1
    beq x0,x0,publish
guard:
    addi x6,x6,-1
    bne x6,x0,publish
    li x10,1
    beq x3,x10,first
    li x3,6
ack:
    li x9,4
    beq x0,x0,publish
mid:
    srli x9,x4,31
    slli x9,x9,1
    li x3,3
    beq x0,x0,publish
low_bit:
    li x3,4
    beq x0,x0,publish
advance_bit:
    slli x4,x4,1
    addi x5,x5,-1
    bne x5,x0,first
    li x3,5
    li x6,808
    beq x0,x0,publish
first:
    li x3,2
    li x9,2
publish:
    mv x21,x9
    beq x0,x0,sample
