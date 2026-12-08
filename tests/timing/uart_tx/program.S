.option norvc
.global _start
_start:
    li x3,0                 # remaining bit periods
    li x4,0                 # unsent bits
    li x5,1                 # line
    li x6,0                 # completion
    li x7,0x10000
    mv x21,x7
    li x7,0x30000
    mv x24,x7
wait:
    li x20,0
    mv x7,x21
    bne x3,zero,advance
    andi x8,x7,1
    beq x6,zero,accept
    mv x6,x8
    j publish
accept:
    beq x8,zero,publish
    srli x4,x7,8
    andi x4,x4,255
    ori x4,x4,256
    li x3,10
    li x5,0
    j publish
advance:
    addi x3,x3,-1
    beq x3,zero,complete
    andi x5,x4,1
    srli x4,x4,1
    j publish
complete:
    li x5,1
    li x6,1
publish:
    slli x8,x6,1
    or x8,x8,x5
    slli x8,x8,16
    mv x21,x8
    j wait
