# All variants enable one pad and drive it High following a register-only
# instruction. Probe the BIO read address formed from the raw encoding.
.option rvc
.globl _start
_start:
    lui x6,0x40
    mv x24,x6
    li x8,1
probe_start:
    .if variant == 0
    c.slli x8,19
    .elseif variant == 1
    c.slli x8,20
    .elseif variant == 2
    c.srli x8,20
    .elseif variant == 3
    c.srai x8,20
    .elseif variant == 4
    .option push
    .option norvc
    lui x0,0x8
    .option pop
    .elseif variant == 5
    lui x0,0xa0
    .else
    .error "unknown variant"
    .endif
publish:
    mv x22,x6
idle:
    beq x0,x0,idle
