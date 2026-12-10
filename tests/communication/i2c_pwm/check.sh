#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
rtl=$(realpath "$1")
oracle=$(realpath "$2")
out=$(realpath -m "$3")
cli=$(realpath "$4")
mkdir -p "$out"
cd "$out"
for layout in full-bank dabao-console; do mkdir -p "$layout"; done
for core in 0 1; do
    if [[ $core == 0 ]]; then src=bus; else src=pwm; fi
    riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$here/$src.S" -o "$src.o"
    riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start "$src.o" -o "$src.elf"
    riscv64-linux-gnu-objdump -d -M numeric "$src.elf" >"$src.dis"
    riscv64-linux-gnu-objcopy -O binary -j .text "$src.elf" "$src.bin"
    for layout in full-bank dabao-console; do
        image=imem.bin
        if [[ $core == 1 ]]; then image=pwm.bin; fi
        "$cli" prepare-imem "$src.dis" --core "$core" --firmware "$src.bin" --layout "$layout" --out "$layout/$image" >"$layout/$src-load.json"
    done
done
for layout in full-bank dabao-console; do
    bash "$here/../../timing/sampled_replay.sh" "$here/replay.cpp" "$rtl" "$oracle" "$out/$layout" "$out/$layout/pwm.bin"
done
# Preserve the original unsnapped timing comparison on the same public pins.
mkdir -p unsnapped
if (cd unsnapped && BIO2RTL_TEST_UNSNAPPED_PWM=1 ../full-bank/replay ../full-bank/imem.bin observed.json ../full-bank/pwm.bin >official.log 2>reason.log); then
    echo 'unexpected unsnapped period match' >&2
    exit 1
fi
grep -Fxq 'unexpected period 131074' unsnapped/reason.log
