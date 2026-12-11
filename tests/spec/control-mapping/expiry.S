.text
.option norvc
.global _start
_start:
    li x13,4128768
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
    li x11,0
sample:
    mv x20,x0
    mv x5,x21
    andi x6,x5,128
    beqz x6,consume
    andi x8,x5,31
    j status
    consume: andi x6,x5,64
    beqz x6,status
    sltiu x6,x8,2
    beqz x6,minus
    li x8,0
    j status
    minus: addi x8,x8,-2
    status: sltiu x6,x8,1
    slli x6,x6,5
    or x10,x6,x8
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
