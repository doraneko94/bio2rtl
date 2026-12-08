#!/usr/bin/env bash
set -euo pipefail
cli=$(realpath "$1")
yosys=$(realpath "$(command -v "$2")")
out=$(realpath -m "$3")
here=$(dirname "$(realpath "$0")")
fixture=$(realpath "$4")
top=$5
shift 5
mkdir -p "$out"
cd "$out"
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$fixture/program.S" -o program.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start program.o -o program.elf
riscv64-linux-gnu-objdump -d -M numeric program.elf >program.dis
riscv64-linux-gnu-objcopy -O binary -j .text program.elf program.bin
export BIO2RTL_PROOF_YOSYS="$yosys"
/usr/bin/time -f '%e %M %x' -o compiler.tsv timeout 1800 prlimit --as=8589934592 -- \
    "$cli" build program.dis -c "$fixture/bio2rtl.toml" --build-dir published >compiler.log
cmp program.bin published/bio_program.bin
bash "$here/sampled_pins.sh" "$out/published" "$fixture/pins.v" "$top" "$yosys" "$@"
