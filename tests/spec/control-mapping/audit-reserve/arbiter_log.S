.text
.option norvc
.global _start
_start:
    li x13,458752
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x9,0
    li x8,0
scan:
    mv x20,x0
    mv x5,x21
    xori x6,x9,-1
    and x6,x6,x5
    andi x6,x6,3
    mv x9,x5
    andi x10,x5,4
    bnez x10,ack
    li x11,3
    beq x6,x11,collision
    andi x10,x8,4
    bnez x10,done
    beqz x6,done
    mv x8,x6
    beq x0,x0,done
ack:
    li x8,0
    beq x0,x0,done
collision:
    ori x8,x8,4
done:
    slli x10,x8,16
    mv x21,x10
    beq x0,x0,scan
