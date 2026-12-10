# Two externally observable sampled words retain a modular distance of one.
# Each receives the same increment from input 0; publication uses both.
.text
.globl _start
_start:
    li x7,0
    li x8,1
    li x21,0
    lui x24,0xff
loop:
    li x20,0
    mv x5,x21
    andi x5,x5,1
    add x7,x7,x5
    add x8,x8,x5
    andi x9,x7,15
    slli x10,x8,4
    or x9,x9,x10
    slli x9,x9,12
    mv x21,x9
    j loop
