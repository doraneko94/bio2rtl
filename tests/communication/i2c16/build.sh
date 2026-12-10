#!/usr/bin/env bash
set -euo pipefail
rtl=$(realpath "$1")
out=$(realpath -m "$2")
zig=$(realpath "$(command -v "${ZIG:-zig}")")
cli=$(realpath "$3")
here=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
cpu=generic_rv32+c
for ((n=16;n<32;n++)); do cpu+="+reserve_x$n"; done
"$zig" cc -target riscv32-freestanding -mcpu="$cpu" -Os -ffreestanding -fno-stack-protector -fno-jump-tables -I"$rtl/sw/include" -c "$here/main.c" -o program.o
echo 'ENTRY(_start) SECTIONS { . = 0; .text : { *(.text._start) *(.text .text.*) } }' >memory.ld
riscv64-linux-gnu-ld -m elf32lriscv -T memory.ld -o program.elf program.o
riscv64-linux-gnu-objdump -d -M numeric program.elf >program.dis
riscv64-linux-gnu-objcopy -O binary -j .text program.elf program.bin
for layout in full-bank dabao-console; do
    mkdir -p "$layout"
    "$cli" prepare-imem program.dis --firmware program.bin --core 0 --layout "$layout" --out "$layout/imem.bin" >"$layout/load.json"
done
