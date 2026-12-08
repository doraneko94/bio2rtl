#!/usr/bin/env bash
# CLI failure modes and an independent second executable, in an empty workspace.
set -euo pipefail
cli=$(realpath "$1")
root=$(cd "$(dirname "$0")/../.." && pwd)
out=$(mktemp -d "${2:-/tmp}/deploy-regression.XXXXXX")
cd "$out"
d="$root/examples/clock_divider_by4/clock_divider_by4.dis"
c="$root/examples/clock_divider_by4/bio2rtl.toml"
reject() {
    local case_name=$1 expected=$2
    shift 2
    if "$@" >"$case_name.log" 2>&1; then echo "unexpected success: $case_name"; exit 1; fi
    grep -Ei "$expected" "$case_name.log" >/dev/null
    echo "$case_name PASS"
}
reject unsupported-board 'invalid value' "$cli" deploy "$d" --board imaginary -o wrong-board
reject requirements 'connector capacity' "$cli" deploy "$d" --max-pins 1 -o requirements
reject board-reset-pin 'connector capacity' "$cli" deploy "$d" --board ulx3s-85 --max-pins 2 -o missing-reset-pin
printf 'bad firmware' >mismatch.bin
reject firmware 'listing and executable differ' "$cli" deploy "$d" --firmware mismatch.bin -o wrong-image
sed 's/gpio = 18/gpio = 16/' "$c" >duplicate.toml
reject duplicate-pin 'duplicate|same|assigned|unique' "$cli" deploy "$d" -c duplicate.toml -o wrong-pin
sed 's/00001137/ffffffff/' "$d" >invalid.dis
sed 's/clock_divider_by4.dis/invalid.dis/' "$c" >invalid.toml
reject invalid-machine 'decode|unsupported|invalid|mismatch' "$cli" deploy invalid.dis -c invalid.toml -o invalid-image
sed 's/00001137.*lui.*$/00000073          ecall/' "$d" >system.dis
sed 's/clock_divider_by4.dis/system.dis/' "$c" >system.toml
reject unsupported-instruction 'unsupported|ecall|decode|unknown' "$cli" deploy system.dis -c system.toml -o system
reject unavailable-tool 'stages failed' env YOSYS="$PWD/no-such-tool" "$cli" deploy "$d" -o missing --board ulx3s-85 --run-tools
test ! -e missing/ulx3s-85/bitstream.ok
printf '%s\n' '#!/bin/sh' 'if [ "$1" = "-V" ]; then exit 0; fi' 'echo deliberate synthesis failure >&2; exit 37' >bad-yosys
chmod +x bad-yosys
reject synthesis 'stages failed' env YOSYS="$PWD/bad-yosys" "$cli" deploy "$d" -o failed --board ulx3s-85 --run-tools
grep -q 'deliberate synthesis failure' failed/ulx3s-85/synthesis.log
test ! -f failed/ulx3s-85/place_route.ok
# Different machine words and reset phase; no filename given to the RTL backend.
cp "$root/examples/clock_divider_by4_75pct/clock_divider_by4_75pct.dis" variant.dis
sed 's/clock_divider_by4_75pct.dis/variant.dis/' "$root/examples/clock_divider_by4_75pct/bio2rtl.toml" >variant.toml
solver=${BIO2RTL_PROOF_YOSYS:-yosys}
"$cli" deploy variant.dis -c variant.toml -o variant --formal-yosys "$solver" --verify-events "$root/tests/deploy/three_quarters.json"
grep -q 'Induction step proven: SUCCESS!' variant/formal.log
reject wrong-contract 'stages failed' "$cli" deploy variant.dis -c variant.toml -o mutant --verify-events "$root/tests/timing/divider_event.json" --formal-yosys "$solver"
grep -Eq 'model found|proof did fail|FAIL!' mutant/formal.log
sed 's/"observed_gpio_mask":327680/"observed_gpio_mask":0/;s/"driven_gpio_mask":262144/"driven_gpio_mask":0/' "$root/tests/deploy/three_quarters.json" >empty-contract.json
reject unobserved-output 'all configured pins' "$cli" deploy variant.dis -c variant.toml -o empty-proof --verify-events empty-contract.json --formal-yosys "$solver"
echo "alternate image and negative proof PASS; logs in $out"
