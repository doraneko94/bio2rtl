#!/usr/bin/env bash
# A fixed reset-to-retirement context on the official CPU, arbitrary operand data.
# $3 is a directory of linked programs with NAME/program.dis.
set -euo pipefail
compiler=$(realpath "$1")
projection=$(realpath "$2")
inputs=$(realpath "$3")
dir=$(realpath -m "$4")
yosys=$(realpath "$(command -v "$5")")
fixture=$(dirname "$(realpath "$0")")
runner=$(realpath target/release/examples/check-retirements)
mkdir -p "$dir"
cd "$dir"
printf '{"status":"INCOMPLETE"}\n' >result.json
cp "$projection"/{regs.sv,core.v} .
# Check the actual Yosys-ready CPU sources from the pinned projection builder.
sha256sum -c "$fixture/elaboration.sha256"
awk '/^proc$/{exit}{print}' "$fixture/../counter_projection/core.ys" >bus.ys
cat >>bus.ys <<'END'
proc
cd picorv32
expose -sep _bus_ -evert c:cpuregs
expose w:launch_next_insn w:reg_pc
cd ..
hierarchy -check -top picorv32
flatten
memory
opt
write_json bus.json
END
"$yosys" -Q -s bus.ys >bus.log
cp "$fixture/retire.v" .
for n in count32 count64 count4x8 shift32 crc32; do
    "$compiler" analyze-gpio "$inputs/$n/program.dis" --retirement-rules --output "$n"
done
"$runner" "$yosys" count32 count64 count4x8 shift32 crc32
