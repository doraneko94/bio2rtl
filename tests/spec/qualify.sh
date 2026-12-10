#!/usr/bin/env bash
# Build real RV32I machine images. Expected functionality stays in the tests.
set -euo pipefail
cli=$(realpath "$1")
out=$(realpath -m "$2")
pioasm=$(realpath "$3")
src=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
python3 "$src/variants.py" "$src/parallel.S"
for file in *.S; do
    n=${file%.S}
    riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 -mno-relax "$file" -o "$n.o"
    riscv64-linux-gnu-ld -m elf32lriscv --no-relax -Ttext=0 "$n.o" -o "$n.elf"
    riscv64-linux-gnu-objdump -d -M numeric,no-aliases "$n.elf" > "$n.dis"
    "$cli" spec --emit-models "$n.dis" -o "$n"
done
for dir in */; do
    for file in "$dir"*.pio; do
        [[ -f "$file" ]] || continue
        "$pioasm" -o json "$file" "$file.json"
    done
done
python3 "$src/check.py"
python3 "$src/platform.py"
