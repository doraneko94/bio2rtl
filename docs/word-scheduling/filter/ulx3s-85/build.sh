#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
rm -f synthesis.ok place_route.ok timing.ok bitstream.ok route.json top.bit
: >stages.tsv
stage() {
    local name=$1 logfile=$2 rc=0
    shift 2
    printf '%q ' "$@" >>stages.tsv
    "$@" >"$logfile" 2>&1 || rc=$?
    printf '\t%s\t%d\n' "$name" "$rc" >>stages.tsv
    return "$rc"
}
yosys_cmd=${YOSYS:-yosys}
nextpnr_cmd=${NEXTPNR_ECP5:-nextpnr-ecp5}
pack_cmd=${ECPPACK:-ecppack}
stage yosys-version yosys-version.log "$yosys_cmd" -V
stage synthesis synthesis.log "$yosys_cmd" -p 'read_verilog -sv ../core.sv top.sv; synth_ecp5 -top top -json synth.json'
touch synthesis.ok
stage nextpnr-version nextpnr-version.log "$nextpnr_cmd" --version
stage place_route route.log "$nextpnr_cmd" --85k --package CABGA381 --speed 6 --seed 1 --json synth.json --lpf pins.lpf --textcfg top.config --report route.json
touch place_route.ok
stage timing timing.log grep 'Max frequency for clock.*PASS' route.log
touch timing.ok
stage ecppack-version ecppack-version.log "$pack_cmd" --version
stage bitstream pack.log "$pack_cmd" top.config top.bit
test -s top.bit
touch bitstream.ok
