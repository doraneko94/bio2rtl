#!/usr/bin/env bash
# Characterize the synchronous sampled core without choosing physical pins.
set -euo pipefail
for root do
    f=$(realpath "$root")
    d="$f/ecp5-core"
    mkdir -p "$d"
    (
        cd "$d"
        "${YOSYS:-yosys}" -p 'read_verilog -sv ../sampled-circuits.sv; synth_ecp5 -top bio_sampled -json core.json' >synth.log
        "${NEXTPNR_ECP5:-nextpnr-ecp5}" --85k --package CABGA381 --speed 6 --out-of-context --freq 25 --seed 1 --json core.json --report route.json >route.log 2>&1
        test -s route.json
    )
done
