.text
.option norvc
.global _start
_start:
    li x13,0xffff0000
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x5,x5,255
    xor x8,x8,x5
    .set k,0
    .rept 127
    srli x11,x8,9
    slli x10,x8,2
    add x8,x8,x10
    addi x8,x8,(k%7)+1
    xor x8,x8,x11
    .set k,k+1
    .endr
    mv x10,x8
    slli x10,x10,16
    mv x21,x10
    beq x0,x0,sample
