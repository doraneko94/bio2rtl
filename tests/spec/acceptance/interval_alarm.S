.text
.option norvc
.global _start
_start:
    li x13,16711680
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
    li x11,255
    beq x8,x11,edge
    addi x8,x8,1
    edge: andi x10,x12,4
    beqz x10,done
    mv x9,x8
    li x8,0
done:
    slli x10,x9,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
