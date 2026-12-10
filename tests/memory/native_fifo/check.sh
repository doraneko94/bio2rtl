#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
rtl=$(realpath "$1")
oracle=$(realpath "$2")
out=$(realpath -m "$3")
cli=$(realpath "$4")
mkdir -p "$out"
cd "$out"
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$here/program.S" -o program.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start program.o -o program.elf
riscv64-linux-gnu-objdump -d -M numeric program.elf > program.dis
riscv64-linux-gnu-objcopy -O binary -j .text program.elf program.bin
for layout in full-bank dabao-console; do
    mkdir -p "$layout"
    "$cli" prepare-imem program.dis --core 0 --firmware program.bin --layout "$layout" --out "$layout/imem.bin" >"$layout/load.json"
    bash "$here/../../timing/sampled_replay.sh" "$here/replay.cpp" "$rtl" "$oracle" "$out/$layout" "$out/$layout/load.json"
done
