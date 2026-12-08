.option norvc
.global _start
_start:
    li x3,11               # qualify idle before detecting a start
    li x4,0                # sample ticks to next decision, minus one
    li x5,0                # receive shift register
    li x6,0                # last good byte
    li x7,0
    mv x21,zero
    li x8,0x3ff0000
    mv x24,x8
wait:
    li x20,0
    mv x8,x21
    andi x8,x8,1
    li x7,0
    li x9,11
    beq x3,x9,qualify
    beq x3,zero,detect
    beq x4,zero,decide
    addi x4,x4,-1
    j publish
qualify:
    beq x8,zero,publish
    li x3,0
    j publish
detect:
    bne x8,zero,publish
    li x4,3
    li x3,1
    beq zero,zero,publish   # no implicit x20 read in the branch operands
decide:
    li x9,1
    bne x3,x9,receive
    bne x8,zero,clear_phase
    li x5,0
    j next_bit
receive:
    li x9,10
    beq x3,x9,stop_bit
    srli x5,x5,1
    slli x9,x8,7
    or x5,x5,x9
next_bit:
    addi x3,x3,1
    li x4,7
    j publish
stop_bit:
    beq x8,zero,framing
    mv x6,x5
    li x7,1
clear_phase:
    li x3,0
    j publish
framing:
    li x3,11
    li x7,2
publish:
    slli x9,x7,8
    or x9,x9,x6
    slli x9,x9,16
    mv x21,x9
    j wait
