.text
.option norvc
.global _start
_start:
    li x13,2031616
    mv x26,x13
    mv x21,x0
    mv x24,x13
    li x7,0
    li x8,0
    li x9,0
sample:
    mv x20,x0
    mv x5,x21
    addi x7,x7,1
    andi x7,x7,15
    xori x6,x5,-1
    and x6,x6,x9
    andi x6,x6,1
    beqz x6,output
    mv x8,x7
output:
    addi x6,x7,-4
    sltiu x6,x6,4
    slli x10,x8,1
    or x10,x10,x6
    mv x9,x5
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
