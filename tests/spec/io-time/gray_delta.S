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
srli x10,x6,1
xor x10,x10,x6
xor x10,x10,x8
mv x8,x6
slli x10,x10,8
slli x10,x10,8
mv x21,x10
j sample
