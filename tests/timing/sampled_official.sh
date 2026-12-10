#!/usr/bin/env bash
# Join the exact artifacts of check.sh to per-PC and peripheral proofs.
set -euo pipefail
cli=$(realpath "$1")
checker=$(realpath "$2")
joiner=$(realpath "$3")
rtl=$(realpath "$4")
projection=$(realpath "$5")
oracle=$(realpath "$6")
out=$(realpath "$7")
yosys=$(realpath "$(command -v "$8")")
here=$(dirname "$(realpath "$0")")
stem=$9
project=${10}
period=${11}
witness=$(realpath "${12}")
reference="$here/../../tools/bio_reference"
mkdir -p "$out/cpu-input/$stem"
cp "$out/$stem.dis" "$out/cpu-input/$stem/program.dis"
cp "$out/$stem.bin" "$out/cpu-input/$stem/program.bin"
cmp "$out/$stem.bin" "$out/published/bio_program.bin"
bash "$reference/quantum_sampling/check.sh" "$rtl" "$out/peripherals/snap" "$yosys" "$period"
bash "$reference/gpio_writes/check.sh" "$rtl" "$out/published/gpio_transfers/gpio_write_rules.v" "$out/peripherals/gpio-writes" "$yosys"
for model in registered-bus-sampled registered-bus-sampled-dabao; do
    cpu="$out/$model"
    bash "$reference/retirement/control.sh" "$cli" "$projection" "$out/cpu-input" "$cpu" "$yosys" "$checker" "$model" "$stem"
    cp "$cpu/$stem/imem.bin" "$cpu/imem.bin"
    bash "$here/sampled_replay.sh" "$witness" "$rtl" "$oracle" "$cpu" "$out/published/sampled_proof.json"
    /usr/bin/time -f '%e %M %x' -o "$cpu/joined.tsv" "$joiner" "$cpu/$stem" "$out/published" "$out/$stem.dis" "$out/$stem.bin" "$cpu/joined" \
        --peripherals "$out/peripherals" --yosys "$yosys" --pin-proof "$out/published/sampled_logic/map/pins.json" --physical "$out/published/$project.structural.v"
done
