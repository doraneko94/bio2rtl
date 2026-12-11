.text
.option norvc
.global _start
_start:
    mv x5,x16           # consume host nonce from FIFO0
    addi x16,x5,1       # before marker on the same FIFO
.ifndef iterations
.set iterations,1
.endif
    li x8,iterations
.ifdef relocate
    nop
.endif
trial:
    access_slots
    addi x16,x5,2       # after marker, including each completed loop iteration
    addi x8,x8,-1
    bne x8,x0,trial
park:
    j park
