#!/usr/bin/env bash
set -euo pipefail
fixture=$(dirname "$(realpath "$0")")
bash "$fixture/../sampled_build.sh" "$@" "$fixture" timeout_pins phase sync1 sync2 x3 x4 pad_data

# Reverse the priority of simultaneous READY and expiration in the firmware.
# The mutant must compile, then fail the independent one-edge induction.
out=$(realpath "$3")
bad="$out/wrong-priority"
mkdir -p "$bad/source"
cp "$fixture/"{bio2rtl.toml,pins.v} "$bad/source/"
awk '/bne x9,x0,success/ { saved=$0; if (getline<=0 || $0 !~ /beq x4,x0,expired/) exit 1; print; print saved; next } { print }' "$fixture/program.S" >"$bad/source/program.S"
if bash "$fixture/../sampled_build.sh" "$1" "$2" "$bad" "$bad/source" timeout_pins phase sync1 sync2 x3 x4 pad_data; then
    echo "Incorrect deadline priority passed" >&2
    exit 1
fi
grep -Fq 'SAT proof finished - model found: FAIL!' "$bad/published/sampled_logic/map/pins.log"
grep -Fq 'SAT proof finished - no model found: SUCCESS!' "$bad/published/sampled_logic/map/pins.log"
test -s "$bad/published/sampled_logic/map/pin-step-failure.json"
