#!/bin/sh
set -eu
here=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
out=${1:?output directory required}
mkdir -p "$out"
out=$(cd "$out" && pwd)
"${BIO2RTL:-bio2rtl}" spec "$here/../program.dis" --emit-models -o "$out/spec"
cp "$out/spec/sampled-circuits.sv" "$out/core.sv"
cp "$here/pins.lpf" "$here/top.sv" "$out/"
cd "$out"
"${YOSYS:-yosys}" -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' >synthesis.log
"${NEXTPNR_ECP5:-nextpnr-ecp5}" --85k --package CABGA381 --speed 6 --seed 1 --json synth.json --lpf pins.lpf --freq 25 --textcfg top.config --report route.json --write routed.json >route.log 2>&1
"${ECPPACK:-ecppack}" --compress top.config top.bit
