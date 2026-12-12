#!/usr/bin/env bash
# Prepare independent per-PC and peripheral SAT evidence for one immutable image.
set -euo pipefail
if [[ $# != 7 ]]; then
    echo "usage: bash prepare_snapped.sh LISTING TR1UM_BUILD PERIOD BIO_SIM CPU_PROJECTION CLI NEW_DIRECTORY" >&2
    exit 2
fi
here=$(dirname "$(realpath "$0")")
listing=$(realpath "$1")
published=$(realpath "$2")
image="$published/bio_program.bin"
period=$3
rtl=$(realpath "$4")
projection=$(realpath "$5")
cli=$(realpath "$6")
out=$(realpath -m "$7")
yosys=$(realpath "$(command -v "${BIO2RTL_PROOF_YOSYS:-yosys}")")
if [[ -e "$out" ]]; then echo "use a new evidence directory" >&2; exit 2; fi
mkdir -p "$out/input/cpu"
cp "$listing" "$out/input/cpu/program.dis"
cp "$image" "$out/input/cpu/program.bin"
ref="$here/../../tools/bio_reference"
bash "$ref/retirement/control.sh" "$cli" "$projection" "$out/input" "$out/work" "$yosys" \
    "$(dirname "$cli")/examples/check-retirement-control" registered-bus-sampled cpu
ln -s work/cpu "$out/cpu"
bash "$ref/quantum_sampling/check.sh" "$rtl" "$out/peripherals/snap" "$yosys" "$period"
bash "$ref/gpio_writes/check.sh" "$rtl" "$published/gpio_transfers/gpio_write_rules.v" "$out/peripherals/gpio-writes" "$yosys"
