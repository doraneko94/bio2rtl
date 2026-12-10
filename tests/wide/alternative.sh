#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "$1")
oracle=$(realpath "$2")
dest=$(realpath -m "$3")
fixture=$(dirname "$(realpath "$0")")
checker=$(realpath "$(dirname "$compiler")/examples/check-wide-firmware")
pin_checker=$(realpath "$(dirname "$compiler")/examples/check-wide-pins")
zig=$(realpath "$(command -v "${ZIG:-zig}")")
cpu=generic_rv32+c
for ((n=16;n<32;n++)); do cpu+="+reserve_x$n"; done
mkdir -p "$dest"
for opt in O2 Os O3; do
    request=10
    if [[ $opt == O3 ]]; then request=11; fi
    mkdir -p "$dest/$opt"
    config="$dest/$opt/alternative.toml"
    sed "s/{name=\"REQ\",gpio=0}/{name=\"REQ\",gpio=$request}/" "$fixture/bio2rtl.toml" >"$config"
    i=0
    for name in count32 count64 count4x8 shift32 crc32; do
        i=$((i+1))
        dir="$dest/$opt/$name"
        mkdir -p "$dir"
        (
            cd "$dir"
            "$zig" cc -target riscv32-freestanding -mcpu="$cpu" -"$opt" -g0 -ffreestanding -fno-stack-protector -fno-jump-tables -DREQ_PIN="$request" -DKIND="$i" -c "$fixture/alternative.c" -o program.o
            riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start program.o -o program.elf
            riscv64-linux-gnu-objdump -d -M numeric program.elf >program.dis
            riscv64-linux-gnu-objcopy -O binary -j .text program.elf program.bin
            /usr/bin/time -o official.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- "$checker" "$name" "$oracle" "$request" >official.json
            /usr/bin/time -o build.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- "$compiler" build program.dis -c "$config" --work-dir work --build-dir published >build.log 2>&1
            /usr/bin/time -o contract.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- "$pin_checker" published "$name" --request "$request" --baseline "$fixture/../../docs/baseline/wide-c-official.json" --baseline-variant "$opt" --yosys "$BIO2RTL_PROOF_YOSYS" pin-contract
        )
    done
done
