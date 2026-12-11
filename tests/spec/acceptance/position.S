.text
.option norvc
.global _start
_start:
    li x13,268369920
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
    xor x12,x7,x5
    and x12,x12,x5
    mv x7,x5
    andi x10,x12,1
    beqz x10,done
    andi x10,x5,2
    beqz x10,up
    addi x8,x8,-1
    beq x0,x0,mask
    up: addi x8,x8,1
    mask: slli x8,x8,10
    slli x8,x8,10
    srli x8,x8,10
    srli x8,x8,10
done:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
