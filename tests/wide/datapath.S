# Test firmware. Assemble with --defsym kind=1..5, link at address zero.
# Ordinary storage x3..x6, BIO GPIO x21, direction-set x24, clear-N x23.
    .option norvc
    .text
    .globl _start
_start:
    li x3, 0
    li x4, 0
    li x5, 0
    li x6, 0
    lui x10, 0x1ff0         # GPIO16..24
    li x11, 0xfeffffff     # clear ACK only
    .if kind == 5
    li x12, 0x04c11db7
    .endif
boot_io:
    mv x21, x0
    mv x24, x10
wait_request:
    mv x7, x21
    andi x1, x7, 1
    beqz x1, wait_request

update:
    andi x1, x7, 64
    beqz x1, enabled
    li x3, 0
    .if kind == 2 || kind == 3
    li x4, 0
    .endif
    .if kind == 3
    li x5, 0
    li x6, 0
    .endif
    beq x0, x0, select_byte
enabled:
    .if kind == 3
    .macro byte_count mask, reg
    andi x1, x7, \mask
    beqz x1, 1f
    addi \reg, \reg, 1
    andi \reg, \reg, 255
1:
    .endm
    byte_count 2, x3
    byte_count 4, x4
    byte_count 8, x5
    byte_count 16, x6
    .else
    andi x1, x7, 2
    beqz x1, select_byte
    .if kind == 1 || kind == 2
    addi x3, x3, 1
    .if kind == 2
    bnez x3, select_byte
    addi x4, x4, 1
    .endif
    .elseif kind == 4 || kind == 5
    srli x1, x7, 5
    andi x1, x1, 1
    .if kind == 4
    slli x3, x3, 1
    or x3, x3, x1
    .else
    srli x8, x3, 31
    xor x1, x1, x8
    slli x3, x3, 1
    beqz x1, select_byte
    xor x3, x3, x12
    .endif
    .else
    .error "unknown test firmware"
    .endif
    .endif

select_byte:
    srli x8, x7, 7
    andi x8, x8, 7
    li x2, 0
    .if kind == 3
    .macro read_byte index, reg
    li x1, \index
    bne x8, x1, 1f
    mv x2, \reg
    beq x0, x0, publish
1:
    .endm
    read_byte 0, x3
    read_byte 1, x4
    read_byte 2, x5
    read_byte 3, x6
    .else
    li x1, 4
    .if kind == 2
    bltu x8, x1, low_word
    addi x8, x8, -4
    mv x2, x4
    beq x0, x0, shift_byte
low_word:
    .else
    bgeu x8, x1, publish
    .endif
    mv x2, x3
shift_byte:
    slli x8, x8, 3
    srl x2, x2, x8
    andi x2, x2, 255
    .endif
publish:
    slli x2, x2, 16
    lui x1, 0x1000
    or x2, x2, x1
    mv x21, x2
wait_release:
    mv x7, x21
    andi x1, x7, 1
    bnez x1, wait_release
    mv x23, x11
    beq x0, x0, wait_request
