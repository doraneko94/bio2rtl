.text
.option norvc
.global _start
_start:
li x13,983040
mv x26,x13
mv x21,x0
mv x24,x13
li x8,0
li x9,0
sample:
mv x20,x0
mv x5,x21
andi x6,x5,15
xor x7,x6,x8
mv x8,x6
andi x11,x5,32
bne x11,x0,clear
andi x11,x5,16
beq x11,x0,done
or x9,x9,x7
j done
clear:
li x9,0
done:
mv x10,x9
slli x10,x10,8
slli x10,x10,8
mv x21,x10
j sample
