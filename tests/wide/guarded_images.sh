#!/usr/bin/env bash
# Additional load images. The original listings, binaries and regressions are
# retained. Assemble the guard and link it immediately after the original text.
set -euo pipefail
inputs=$(realpath "$1")
out=$(realpath -m "$2")
mkdir -p "$out"
cd "$out"
printf '.option norvc\n.text\naddi x0,x0,0\n' >guard.S
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 guard.S -o guard.o
for name in count32 count64 count4x8 shift32 crc32; do
    mkdir -p "$name"
    riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start "$inputs/$name/source.o" guard.o -o "$name/program.elf"
    riscv64-linux-gnu-objdump -d -M numeric "$name/program.elf" >"$name/program.dis"
    riscv64-linux-gnu-objcopy -O binary -j .text "$name/program.elf" "$name/program.bin"
    cp "$inputs/$name/program.bin" "$name/expected.bin"
    printf '\x13\x00\x00\x00' >>"$name/expected.bin"
    cmp "$name/expected.bin" "$name/program.bin"
done
