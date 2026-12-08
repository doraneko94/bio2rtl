#!/usr/bin/env bash
# Check the full-size recurrent datapath of the executable independently of
# the scheduling loop. Timing and host startup have separate obligations.
set -euo pipefail
cli=$(realpath "$1")
yosys=$(realpath "$(command -v "$2")")
out=$(realpath -m "$3")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$fixture/meter.S" -o meter.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start meter.o -o meter.elf
riscv64-linux-gnu-objdump -d -M numeric meter.elf >meter.dis
riscv64-linux-gnu-objcopy -O binary -j .text meter.elf meter.bin
"$cli" prepare-imem meter.dis --firmware meter.bin --core 0 --layout full-bank --out imem.bin >load.json
/usr/bin/time -f '%e %M %x' -o build.tsv timeout 1800 prlimit --as=8589934592 -- \
    "$cli" analyze-updates meter.dis --entry update --exit publish --live 3,4,5 \
    --initial-entry _start --initial-exit boot_io --registered --yosys "$yosys" --output data
cd data/inductive/registered
cp "$fixture/data.v" contract.v
cat >meter.ys <<'YS'
read_verilog ../cells.v mapped.v contract.v
hierarchy -check -top meter_data
proc
flatten
opt
check -assert
sat -seq 2 -set-at 1 initialize 1 -prove-skip 1 -prove ok 1 -verify
sat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify
sat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove wrong_byte 1 -falsify -dump_json wrong-byte.json
YS
/usr/bin/time -f '%e %M %x' -o proof.tsv timeout 1800 prlimit --as=8589934592 -- "$yosys" -Q -s meter.ys >proof.log
cd "$out"
export BIO2RTL_PROOF_YOSYS="$yosys"
/usr/bin/time -f '%e %M %x' -o compiler.tsv timeout 1800 prlimit --as=8589934592 -- \
    "$cli" build meter.dis -c "$fixture/bio2rtl.toml" --build-dir published >compiler.log
bash "$fixture/../sampled_pins.sh" "$out/published" "$fixture/pins.v" meter_pins "$yosys" phase sync1 sync2 x3 x4 pad_data
