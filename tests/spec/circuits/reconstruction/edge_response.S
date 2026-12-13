# Input 16 changing to high advances the response state 2 -> 5 -> 2.
# On a falling edge the current response state sets or clears output 18.
.section .text
.globl _start
_start:
    lui x6,0x10
    lui x7,0x40
    xori x11,x7,-1
    li x8,0
    li x9,2
    mv x24,x7
poll:
    mv x5,x21
    and x5,x5,x6
    beq x5,x8,poll
    mv x8,x5
    beqz x5,respond
    xori x9,x9,7
    j poll
respond:
    li x10,5
    bne x9,x10,low
    mv x22,x7
    j poll
low:
    mv x23,x11
    j poll
