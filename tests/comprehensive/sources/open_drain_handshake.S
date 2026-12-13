.text
.option norvc
.global _start
_start:
    li x15,65552
    mv x26,x15
    li x15,16
    mv x25,x15
    li x15,65536
    mv x21,x0
    mv x24,x15
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x12,x5,8
    bnez x12,reset
    beqz x8,idle
    li x12,1
    beq x8,x12,read_bus
    li x12,2
    beq x8,x12,ack
    andi x12,x5,1
    bnez x12,show
    li x8,0
    beq x0,x0,show
idle:
    andi x12,x5,1
    beqz x12,show
    li x8,1
    andi x12,x5,2
    beqz x12,show
    li x12,16
    mv x24,x12
    beq x0,x0,show
read_bus:
    srli x9,x5,4
    andi x9,x9,1
    li x8,2
    beq x0,x0,show
ack:
    andi x12,x5,4
    beqz x12,show
    li x8,3
    beq x0,x0,release
reset:
    li x8,0
    li x9,0
release:
    li x12,16
    mv x25,x12
show:
    mv x12,x9
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
