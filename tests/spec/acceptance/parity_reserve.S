.text
.option norvc
.global _start
_start:
    li x13,65536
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
    srli x10,x5,2
    xor x8,x10,x5
    srli x10,x8,1
    xor x8,x8,x10
    andi x8,x8,1
done:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
