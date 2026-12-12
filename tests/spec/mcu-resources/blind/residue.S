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
    andi x6,x5,8
    beqz x6,idle
    slli x6,x7,2
    add x7,x7,x6
    andi x6,x5,7
    add x7,x7,x6
    andi x7,x7,31
    j output
idle:
    xori x7,x7,7
output:
    mv x10,x7
    mv x9,x5
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
