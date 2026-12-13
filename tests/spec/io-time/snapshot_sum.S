.text
.option norvc
.global _start
_start:
li x13,4128768
mv x26,x13
mv x21,x0
mv x24,x13
li x8,0
li x9,0
sample:
mv x20,x0
mv x5,x21
andi x6,x5,16
beq x6,x0,update
mv x9,x8
update:
andi x6,x5,32
bne x6,x0,clear
andi x7,x5,15
add x8,x8,x7
andi x8,x8,63
j done
clear:
li x8,0
done:
mv x10,x9
slli x10,x10,8
slli x10,x10,8
mv x21,x10
j sample
