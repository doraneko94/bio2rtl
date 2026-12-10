.option norvc
.global _start
_start:
.irp r,1,2,3,4,5,6,8,9,10,11
    li x\r,0
.endr
    li x7,1                # TX shift, bit zero is the line
    li x13,0x01000000
    mv x21,x13
    li x13,0x7fff0000
    mv x24,x13
sample:
    li x20,0
    mv x12,x21
    andi x13,x12,7
    srli x12,x12,8
    andi x12,x12,255
    slli x12,x12,8
    or x12,x12,x13         # low bits 3..7 accumulate one-sample events
    beq x8,x0,tx_start
    andi x13,x8,7
    bne x13,x0,tx_count
    srli x7,x7,1
tx_count:
    addi x8,x8,-1
    andi x8,x8,127
    beq x0,x0,tx_enqueue
tx_start:
    li x7,1
    beq x5,x0,tx_enqueue
    andi x7,x1,255
    slli x7,x7,1
    ori x7,x7,512
    li x8,79
    srli x1,x1,8
    slli x13,x2,24
    or x1,x1,x13
    srli x2,x2,8
    addi x5,x5,-1
tx_enqueue:
    andi x13,x12,2
    beq x13,x0,rx_host
    li x13,8
    beq x5,x13,rx_host
    srli x14,x12,8
    slli x13,x5,3
    sll x14,x14,x13
    sltiu x13,x5,4
    beq x13,x0,tx_upper
    or x1,x1,x14
    beq x0,x0,tx_added
tx_upper:
    or x2,x2,x14
tx_added:
    addi x5,x5,1
    ori x12,x12,8
rx_host:
    andi x13,x12,4
    beq x13,x0,rx_line
    beq x6,x0,rx_line
    andi x11,x3,255
    srli x3,x3,8
    slli x13,x4,24
    or x3,x3,x13
    srli x4,x4,8
    addi x6,x6,-1
    ori x12,x12,16
rx_line:
    andi x13,x12,1
    beq x9,x0,arm
    li x14,1
    beq x9,x14,start
    andi x14,x9,7
    li x15,5
    bne x14,x15,advance
    li x14,5
    beq x9,x14,start_center
    li x14,77
    beq x9,x14,stop_center
    srli x10,x10,1
    slli x13,x13,7
    or x10,x10,x13
advance:
    addi x9,x9,1
    andi x9,x9,127
    beq x0,x0,publish
arm:
    mv x9,x13
    beq x0,x0,publish
start:
    bne x13,x0,publish
    li x9,2
    beq x0,x0,publish
start_center:
    beq x13,x0,advance
    li x9,1
    beq x0,x0,publish
stop_center:
    beq x13,x0,bad_stop
    li x9,1
    li x14,8
    beq x6,x14,overrun
    slli x14,x6,3
    sll x15,x10,x14
    sltiu x14,x6,4
    beq x14,x0,rx_upper
    or x3,x3,x15
    beq x0,x0,rx_added
rx_upper:
    or x4,x4,x15
rx_added:
    addi x6,x6,1
    beq x0,x0,publish
overrun:
    ori x12,x12,32
    beq x0,x0,publish
bad_stop:
    li x9,0
    ori x12,x12,64
publish:
    andi x12,x12,120
    sltiu x13,x5,8
    xori x13,x13,1
    slli x13,x13,1
    or x12,x12,x13
    sltu x13,x0,x6
    slli x13,x13,2
    or x12,x12,x13
    andi x13,x7,1
    or x12,x12,x13
    slli x12,x12,24
    slli x13,x11,16
    or x12,x12,x13
    mv x21,x12
    beq x0,x0,sample
