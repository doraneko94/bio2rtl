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
    andi x6,x5,4
    beqz x6,shift
    xori x8,x7,17
shift:
    xori x6,x9,-1
    and x6,x6,x5
    andi x6,x6,2
    beqz x6,done
    slli x7,x7,1
    andi x6,x5,1
    or x7,x7,x6
    andi x7,x7,31
done:
    mv x10,x8
    mv x9,x5
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
