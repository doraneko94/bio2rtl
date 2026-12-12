.text
.option norvc
.global _start
_start:
    li x13,4128768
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
    beqz x6,decay
    andi x6,x5,7
    slli x8,x6,1
    add x6,x6,x8
    addi x6,x6,1
    add x7,x7,x6
    andi x7,x7,63
    j done
decay:
    srli x7,x7,1
done:
    mv x10,x7
    mv x9,x5
    slli x10,x10,8
    slli x10,x10,8
    mv x21,x10
    j sample
