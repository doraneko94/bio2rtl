.option norvc
.global _start
_start:
    li x3,0               # phase
    li x4,0               # pending duty
    li x5,0               # active duty
    li x7,0x01000000
    mv x26,x7
    li x21,0
    mv x24,x7
    li x27,0              # status read does not wait for a matching event
sample:
    li x20,0
    sltu x8,x3,x5
    slli x8,x8,24
    mv x21,x8
    mv x8,x30
    and x8,x8,x7
    beq x8,x0,advance
    mv x4,x16
advance:
    addi x3,x3,1
    andi x3,x3,255
    bne x3,x0,sample
    mv x5,x4
    beq x0,x0,sample
