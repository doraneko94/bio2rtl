.option norvc
.global _start
_start:
.irp r,1,2,3,4,5,6,7,8,9,10,11,12,14
    li x\r,0
.endr
    mv x21,zero
    li x15,0x3fff0000
    mv x24,x15
wait:
    li x20,0
    mv x13,x21
    slli x13,x13,19           # keep input GPIO0..12
    srli x13,x13,19
    andi x15,x13,1024
    beq x15,zero,try_pop
    slli x14,x14,8
    andi x15,x13,255
    or x14,x14,x15
try_pop:
    srli x15,x13,12
    beq x15,zero,try_push
    beq x11,zero,try_push
    mv x15,x9
.irp slot,1,2,3,4,5,6,7
    beq x15,zero,pop\slot
    addi x15,x15,-1
.endr
    mv x12,x8
    beq zero,zero,popped
.irp slot,1,2,3,4,5,6,7
pop\slot:
    mv x12,x\slot
    beq zero,zero,popped
.endr
popped:
    addi x9,x9,1
    andi x9,x9,7
    addi x11,x11,-1
    li x15,8192
    or x13,x13,x15
try_push:
    srli x15,x13,11
    andi x15,x15,1
    beq x15,zero,report
    li x15,8
    beq x11,x15,report
    mv x15,x10
.irp slot,1,2,3,4,5,6,7
    beq x15,zero,push\slot
    addi x15,x15,-1
.endr
    mv x8,x14
    beq zero,zero,pushed
.irp slot,1,2,3,4,5,6,7
push\slot:
    mv x\slot,x14
    beq zero,zero,pushed
.endr
pushed:
    addi x10,x10,1
    andi x10,x10,7
    addi x11,x11,1
    li x15,16384
    or x13,x13,x15
report:
    srli x15,x13,8
    andi x15,x15,3
    slli x15,x15,3
    srl x15,x12,x15
    andi x15,x15,255
    slli x15,x15,16
    srli x13,x13,13
    slli x13,x13,4
    or x13,x13,x11
    slli x13,x13,24
    or x15,x15,x13
    mv x21,x15
    beq zero,zero,wait
