#!/usr/bin/env bash
# Rebuild both submission designs from the instruction bytes in the tracked listings.
set -euo pipefail
out=$(realpath -m "${1:?usage: reproduce_fpga.sh NEW_DIRECTORY [ulx3s-85|arty-a7-100]}")
board=${2:-ulx3s-85}
case $board in ulx3s-85|arty-a7-100) ;; *) echo "Unsupported demo board: $board" >&2; exit 2;; esac
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cli=${BIO2RTL:-"$root/target/release/bio2rtl"}
mkdir -p "$(dirname "$out")"
mkdir "$out"
if [[ $board == ulx3s-85 ]]; then
    common=(--run-tools)
else
    # Vivado is optional when preparing the project on another machine.
    common=()
    if command -v vivado >/dev/null; then common+=(--run-tools); fi
fi
common+=(--board "$board" --verilator "${VERILATOR:-verilator}" --device-db technology/deployment/devices.json)
"$cli" deploy examples/clock_divider_by4/clock_divider_by4.dis -o "$out/divider" "${common[@]}" \
    --testbench tests/deploy/divider_tb.sv --verify-events tests/timing/divider_event.json \
    --formal-yosys "${BIO2RTL_PROOF_YOSYS:-yosys}" --requirements technology/deployment/io-3v3.json
"$cli" deploy examples/i2c_gpio_2bit/i2c-gpio-hw.dis -o "$out/i2c" "${common[@]}" \
    --testbench tests/deploy/i2c_tb.sv --requirements technology/deployment/io-3v3-400khz.json
if [[ $board == ulx3s-85 ]]; then
    for design in divider i2c; do
        "$cli" report-hardware "$out/$design" --record "tests/deploy/hardware/$design.json" -o "$out/$design-report"
    done
fi
