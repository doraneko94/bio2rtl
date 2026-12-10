    .option norvc
    .text
    .globl _start
_start:
    li x3, 0                  # sample count
    li x4, 0                  # last completed count
    li x5, 0                  # selected byte on GPIO16..23
boot_io:
    li x21, 0
    lui x6, 0xff0
    mv x24, x6
sample:
    li x20, 0                 # wait for the next Quantum
    mv x7, x21
update:
    andi x6, x7, 1
    sltu x8, x0, x3
    xori x9, x6, 1
    and x8, x8, x9            # first Low following nonzero count
    sub x8, x0, x8
    xor x9, x3, x4
    and x9, x9, x8
    xor x4, x4, x9
    sltiu x8, x3, -1          # saturating increment
    add x3, x3, x8
    sub x6, x0, x6
    and x3, x3, x6
    andi x8, x7, 8
    sltiu x8, x8, 1
    sub x8, x0, x8
    and x3, x3, x8
    and x4, x4, x8
    srli x9, x7, 1
    andi x9, x9, 3
    slli x9, x9, 3
    srl x5, x4, x9
    andi x5, x5, 255
    slli x5, x5, 16
publish:
    mv x21, x5
    beq x0, x0, sample
