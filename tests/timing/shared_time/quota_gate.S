.text
.global _start
_start:
    lui x10,0xf0
    mv x26,x10
    mv x24,x10
    li x8,7
loop:
    mv x20,x0
    mv x5,x21
    andi x6,x5,8
    beq x6,x0,add_quota
    addi x8,x8,-1
    j store
add_quota:
    andi x6,x5,3
    add x8,x8,x6
store:
    andi x8,x8,15
    slli x7,x8,16
    mv x21,x7
    j loop
