    .option norvc
    .text
    .globl _start
_start:
    li x3,0                   # idle, low, high, trailing low, done
    li x4,0                   # transmit shift register
    li x5,0                   # receive shift register
    li x6,0                   # bits remaining
    li x7,0                   # previous byte
    li x21,0x04000000         # CS_n high
    li x9,0x0fff0000
    mv x24,x9
sample:
    li x20,1
    mv x8,x21
    beq x3,x0,idle
    li x9,1
    beq x3,x9,rise
    li x9,2
    beq x3,x9,fall
    li x9,3
    beq x3,x9,finish
    andi x9,x8,1
    bne x9,x0,done
    li x3,0
    beq x0,x0,inactive
idle:
    andi x9,x8,1
    beq x9,x0,inactive
    srli x4,x8,8
    andi x4,x4,255
    li x6,8
    li x5,0
    li x3,1
    beq x0,x0,low
rise:
    li x3,2
    srli x10,x4,7
    slli x10,x10,1
    ori x10,x10,1
    beq x0,x0,publish
fall:
    slli x5,x5,1
    srli x9,x8,1
    andi x9,x9,1
    or x5,x5,x9
    andi x5,x5,255
    addi x6,x6,-1
    beq x6,x0,trailing
    slli x4,x4,1
    andi x4,x4,255
    li x3,1
low:
    srli x10,x4,7
    slli x10,x10,1
    beq x0,x0,publish
trailing:
    li x3,3
    beq x0,x0,low
finish:
    mv x7,x5
    li x3,4
done:
    li x10,12
    beq x0,x0,publish
inactive:
    li x10,4
publish:
    slli x10,x10,24
    slli x9,x7,16
    or x10,x10,x9
    mv x21,x10
    beq x0,x0,sample
