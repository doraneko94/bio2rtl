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
    andi x10,x5,1
    beqz x10,finish
    li x11,255
    beq x8,x11,done
    addi x8,x8,1
    beq x0,x0,done
    finish: bgeu x9,x8,clear
    mv x9,x8
    clear: li x8,0
done:
    slli x10,x9,8
    slli x10,x10,8
    mv x21,x10
    beq x0,x0,sample
