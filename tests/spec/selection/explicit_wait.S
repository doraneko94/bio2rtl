# Historical write-plus-read diagnostic. Only the write is a documented wait.
.text
.option norvc
.global _start
_start:
    lui x5,1
    addi x24,x5,0
again:
    addi x20,x0,0
    addi x7,x20,0
    addi x6,x21,0
    andi x6,x6,1
    slli x21,x6,12
    jal x0,again
