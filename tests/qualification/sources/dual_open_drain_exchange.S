.text
.option norvc
.global _start
_start:
    li x15,196704
    mv x26,x15
    mv x21,x0
    li x12,96
    mv x25,x12
    li x15,196608
    mv x24,x15
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x12,x5,16
    bnez x12,clear
    beqz x8,idle
    li x12,1
    beq x8,x12,read_bus
    li x12,2
    beq x8,x12,wait_ack
    andi x12,x5,1
    bnez x12,show
    li x8,0
    beq x0,x0,show
idle:
    andi x12,x5,1
    beqz x12,show
    andi x12,x5,6
    slli x12,x12,4
    mv x24,x12
    li x8,1
    beq x0,x0,show
read_bus:
    srli x9,x5,5
    andi x9,x9,3
    li x8,2
    beq x0,x0,show
wait_ack:
    andi x12,x5,8
    beqz x12,show
    li x8,3
    beq x0,x0,release
clear:
    li x8,0
    li x9,0
release:
    li x12,96
    mv x25,x12
show:
    mv x12,x9
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
