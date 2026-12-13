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
    xor x12,x7,x5
    and x12,x12,x5
    mv x7,x5
    andi x10,x5,128
    beqz x10,shift
    andi x8,x5,127
    slli x8,x8,8
    ori x8,x8,165
    beq x0,x0,done
    shift: andi x10,x12,64
    beqz x10,done
    slli x8,x8,1
done:
    srli x11,x8,15
    andi x11,x11,1
    slli x10,x11,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
