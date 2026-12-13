.text
.option norvc
.global _start
_start:
    li x13,196608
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
    andi x10,x5,128
    bnez x10,release
    bnez x8,done
    andi x8,x5,1
    bnez x8,done
    andi x8,x5,2
    beq x0,x0,done
    release: li x8,0
done:
    slli x10,x8,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
