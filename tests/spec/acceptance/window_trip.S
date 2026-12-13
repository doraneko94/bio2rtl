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
    sltiu x10,x5,37
    bnez x10,outside
    sltiu x10,x5,193
    beqz x10,outside
    sltiu x10,x5,75
    bnez x10,done
    sltiu x10,x5,158
    beqz x10,done
    li x8,0
    beq x0,x0,done
    outside: li x8,1
done:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
