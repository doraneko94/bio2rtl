# Dedicated 3.3 V pads. PB1/2/3: COUNT/CAPTURE/RESET.
# PC0..3,PC7,8,10,11: low and high data nibbles.
.option norvc
.text
.global _start
_start:
    li x5,14
    mv x26,x5
    mv x25,x5                  # release only the three input pads
    li x5,0x0d8f0000
    mv x26,x5
    mv x21,x0
    mv x24,x5                  # enable only the eight outputs
    li x6,2                    # idle history: count high, capture low
    li x8,0                    # counter
    li x9,0                    # captured value
sample:
    mv x20,x0
    mv x5,x21                  # one coherent pad sample per iteration
    andi x5,x5,14
    andi x10,x5,8
    bnez x10,clear
    xor x10,x6,x5
    and x11,x10,x6
    andi x11,x11,2
    beqz x11,capture_test
    addi x8,x8,1
    andi x8,x8,255
capture_test:
    and x11,x10,x5
    andi x11,x11,4
    beqz x11,publish
    mv x9,x8                   # simultaneous edges capture incremented count
    j publish
clear:
    li x8,0
    li x9,0
publish:
    mv x6,x5                   # track levels even while reset is held
    andi x10,x9,15
    slli x10,x10,16
    andi x12,x9,192
    slli x12,x12,19
    add x12,x12,x12
    andi x11,x9,48
    slli x11,x11,19
    or x10,x10,x11
    or x10,x10,x12
    mv x21,x10
    j sample
