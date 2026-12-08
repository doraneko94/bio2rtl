    .option norvc
    .text
    .globl _start
_start:
    li x3,0                 # elapsed slot count plus one while busy
    li x4,0                 # command for the active operation
    li x5,0                 # completed
    li x6,0                 # retained result
    li x21,0
    li x7,0x30000
    mv x24,x7
    li x7,8                 # open-drain DQ enable
sample:
    li x20,0
    mv x8,x21
    bne x3,x0,busy
    andi x9,x8,1
    beq x5,x0,ready
    mv x5,x9
    beq x0,x0,publish
ready:
    beq x9,x0,publish
    srli x4,x8,1
    andi x4,x4,3
    mv x24,x7
    li x3,1
    beq x0,x0,publish
busy:
    beq x4,x0,reset_slot
    li x9,1
    beq x4,x9,write_zero
    li x9,3
    bne x3,x9,read_sample
    mv x25,x7
read_sample:
    bne x4,x9,bit_end
    li x9,7
    bne x3,x9,bit_end
    srli x6,x8,3
    andi x6,x6,1
    beq x0,x0,bit_end
write_zero:
    li x9,32
    bne x3,x9,bit_end
    mv x25,x7
bit_end:
    li x9,35
    beq x0,x0,check_end
reset_slot:
    li x9,250
    bne x3,x9,presence
    mv x25,x7
presence:
    li x9,286
    bne x3,x9,reset_end
    srli x6,x8,3
    andi x6,x6,1
    xori x6,x6,1
reset_end:
    li x9,499
    addi x9,x9,1
check_end:
    beq x3,x9,complete
    addi x3,x3,1
    beq x0,x0,publish
complete:
    li x3,0
    li x5,1
publish:
    slli x9,x6,1
    or x9,x9,x5
    slli x9,x9,16
    mv x21,x9
    beq x0,x0,sample
