.option norvc
.global _start
_start:
    li x15,0x20000
    mv x26,x15             # only SDA outputs are owned by core 0
    mv x25,x15
    li x21,0
    li x3,0                # 0 idle, 1 address, 2 data
    li x4,0                # rising edges, including acknowledge
    li x5,0                # received byte
    li x6,0                # mode after address/data
idle_high:
    mv x7,x21
    srli x7,x7,16
    andi x7,x7,3
    li x8,3
    bne x7,x8,idle_high
poll:
    mv x8,x21
    srli x8,x8,16
    andi x8,x8,3
    xor x9,x8,x7
    beq x9,x0,poll
    and x10,x7,x8
    mv x7,x8
    andi x10,x10,1
    bne x10,x0,start_stop
    beq x3,x0,poll
    andi x9,x9,1
    beq x9,x0,poll
    andi x9,x8,1
    beq x9,x0,fall
    addi x4,x4,1
    li x9,9
    beq x4,x9,poll
    slli x5,x5,1
    srli x8,x8,1
    or x5,x5,x8
    li x9,8
    bne x4,x9,poll
    li x9,1
    bne x3,x9,data
    li x9,0x84
    li x6,0
    bne x5,x9,poll
    li x6,2
    beq x0,x0,poll
data:
    mv x16,x5
    li x6,2
    beq x0,x0,poll
fall:
    li x9,8
    beq x4,x9,ack
    li x9,9
    bne x4,x9,poll
    mv x25,x15
    mv x3,x6
    li x4,0
    li x5,0
    beq x0,x0,poll
ack:
    beq x6,x0,poll
    mv x24,x15
    beq x0,x0,poll
start_stop:
    mv x25,x15
    li x3,0
    li x4,0
    li x5,0
    li x6,0
    andi x9,x8,2
    bne x9,x0,poll
    li x3,1
    beq x0,x0,poll
