.text
.option norvc
.global _start
_start:
    li x15,65536
    mv x26,x15
    mv x21,x0
    mv x24,x15
    li x9,0
    li x10,0
    li x11,0
    li x6,0
sample:
    mv x20,x0
    mv x5,x21
    not x7,x6
    and x7,x7,x5
    mv x6,x5
    andi x12,x5,16
    beqz x12,off
    andi x12,x7,8
    beqz x12,load
    srli x13,x5,5
    andi x13,x13,255
    bgeu x13,x10,off
    li x11,1
    beq x0,x0,load
off:
    li x11,0
load:
    andi x12,x7,4
    beqz x12,receive
    mv x10,x9
receive:
    andi x12,x7,2
    beqz x12,show
    andi x13,x5,1
    slli x9,x9,1
    add x9,x9,x13
    andi x9,x9,255
show:
    mv x12,x11
publish:
    slli x12,x12,16
    mv x21,x12
    beq x0,x0,sample
