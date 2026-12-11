# Two contacts. Count disagreeing samples modulo four and publish the prior count.
# GPIO2 synchronously clears the count and has priority.
.text
.option norvc
.globl _start
_start:
    lui x5,3
    addi x24,x5,0
    addi x6,x0,0
tick:
    slli x21,x6,12
    addi x20,x0,0
    addi x7,x21,0
    srli x8,x7,1
    xor x8,x8,x7
    andi x8,x8,1
    add x6,x6,x8
    andi x6,x6,3
    andi x8,x7,4
    beq x8,x0,tick
    addi x6,x0,0
    jal x0,tick
