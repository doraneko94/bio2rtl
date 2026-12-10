    .option norvc
    .text
    .globl _start
_start:
    li x1,0                 # phase: wait reset, wait release, presence, ready, bit
    li x2,0                 # continuous low samples
    li x3,0                 # age of presence or bit
    li x4,0                 # number of complete bits in this byte
    li x5,0                 # transmit mode
    li x6,0                 # remaining transmit bits
    li x7,0                 # assembled receive bits
    li x8,0                 # sampled receive bit
    li x9,0                 # previous completed receive byte
    li x10,0                # byte completion toggle
    li x11,0                # drive DQ low
    li x12,8
    li x21,0
    li x13,0xff010000
    mv x24,x13
sample:
    li x20,1
    mv x13,x21
    andi x14,x13,8
    bne x14,x0,high
    li x15,240
    beq x2,x15,reset_bus
    addi x2,x2,1
    bne x2,x15,normal
reset_bus:
    li x1,1
    li x3,0
    li x4,0
    li x11,0
    beq x0,x0,publish
high:
    li x2,0
normal:
    beq x1,x0,publish
    li x15,1
    bne x1,x15,check_presence
    beq x14,x0,publish
    li x1,2
    li x3,0
    beq x0,x0,publish
check_presence:
    li x15,2
    bne x1,x15,check_slot
    addi x3,x3,1
    li x15,15
    bne x3,x15,end_presence
    li x11,1
end_presence:
    li x15,75
    bne x3,x15,publish
    li x11,0
    li x1,5                 # wait until own released DQ has propagated through synchronization
    li x3,0
    beq x0,x0,publish
check_slot:
    li x15,5
    bne x1,x15,slot_state
    beq x14,x0,publish
    li x1,3
    beq x0,x0,publish
slot_state:
    li x15,3
    bne x1,x15,in_bit
    bne x14,x0,publish
    li x1,4
    li x3,0
    bne x4,x0,start_bit
    andi x5,x13,1
    srli x6,x13,8
    andi x6,x6,255
    li x7,0
start_bit:
    andi x11,x6,1
    xori x11,x11,1
    and x11,x11,x5
    beq x0,x0,publish
in_bit:
    li x15,26
    beq x3,x15,wait_high
    addi x3,x3,1
    li x15,12
    bne x3,x15,release_bit
    srli x8,x14,3
release_bit:
    li x15,22
    bne x3,x15,publish
    li x11,0
    beq x0,x0,publish
wait_high:
    beq x14,x0,publish
    slli x15,x8,7
    srli x7,x7,1
    or x7,x7,x15
    srli x6,x6,1
    addi x4,x4,1
    li x1,3
    li x3,0
    li x15,8
    bne x4,x15,publish
    li x4,0
    xori x10,x10,1
    bne x5,x0,publish
    mv x9,x7
publish:
    beq x11,x0,release_dq
    mv x24,x12
    beq x0,x0,data
release_dq:
    mv x25,x12
data:
    slli x15,x9,24
    slli x14,x10,16
    or x15,x15,x14
    mv x21,x15
    beq x0,x0,sample
