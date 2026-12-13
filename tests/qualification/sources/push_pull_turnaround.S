.text
.option norvc
.global _start
_start:
    li x15,65552
    mv x26,x15
    mv x21,x0
    li x12,16
    mv x25,x12
    li x15,65536
    mv x24,x15
    li x8,0
    li x9,0
    li x10,0
sample:
    mv x20,x0
    mv x5,x21
    andi x12,x5,8
    bnez x12,clear
    beqz x8,idle
    li x12,1
    beq x8,x12,drive
    li x12,2
    beq x8,x12,wait_ack
    andi x12,x5,1
    bnez x12,show
    li x8,0
    beq x0,x0,show
idle:
    andi x12,x5,1
    beqz x12,show
    srli x9,x5,4
    andi x9,x9,1
    andi x10,x5,2
    slli x10,x10,3
    li x8,1
    beq x0,x0,show
drive:
    li x12,16
    mv x24,x12
    li x8,2
    beq x0,x0,show
wait_ack:
    andi x12,x5,4
    beqz x12,show
    li x8,3
    beq x0,x0,release
clear:
    li x8,0
    li x9,0
    li x10,0
release:
    li x12,16
    mv x25,x12
show:
    slli x12,x9,16
    or x12,x12,x10
    mv x21,x12
    beq x0,x0,sample
