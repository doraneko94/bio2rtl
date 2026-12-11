.text
.option norvc
.global _start
_start:
    li x13,16711680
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
    bnez x6,restart
    andi x6,x5,64
    beqz x6,pub
    andi x6,x5,15
    add x8,x8,x6
    addi x11,x11,1
    li x6,4
    bne x11,x6,pub
    mv x9,x8
    restart: li x8,0
    li x11,0
    pub: mv x10,x9
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
