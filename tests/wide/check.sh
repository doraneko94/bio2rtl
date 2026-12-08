#!/usr/bin/env bash
# Build an executable for each fixed contract, including symbols for the
# generic cutpoint checker. Compare linked bytes to the compiler's decoder.
set -eu
oracle=$(realpath "$1")
dest=$(realpath -m "$2")
fixture=$(dirname "$(realpath "$0")")
cargo build --locked --example check-wide-firmware
checker=$(realpath target/debug/examples/check-wide-firmware)
i=0
for program in count32 count64 count4x8 shift32 crc32; do
    i=$((i+1))
    mkdir -p "$dest/$program"
    (
        cd "$dest/$program"
        riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 --defsym kind="$i" "$fixture/datapath.S" -o source.o
        riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start source.o -o program.elf
        riscv64-linux-gnu-objdump -d -M numeric program.elf >program.dis
        riscv64-linux-gnu-objcopy -O binary -j .text program.elf program.bin
        /usr/bin/time -o official.tsv -f '%e\t%M\t%x' \
            timeout 1800 prlimit --as=8589934592 -- "$checker" "$program" "$oracle" >result.json
    )
done
