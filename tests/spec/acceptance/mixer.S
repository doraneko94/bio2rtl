.text
.option norvc
.global _start
_start:
    li x13,4294901760
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x7,0
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    andi x5,x5,255
    xor x8,x8,x5
    .set round,0
    .rept 194
    slli x10,x8,3
    add x8,x8,x10
    xori x8,x8,(round % 13)+1
    srli x10,x8,7
    xor x8,x8,x10
    .set round,round+1
    .endr
done:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
