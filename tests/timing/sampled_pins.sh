#!/usr/bin/env bash
set -euo pipefail
published=$(realpath "$1")
contract=$(realpath "$2")
top=$3
yosys=$(realpath "$4")
shift 4
cd "$published/sampled_logic/map"
echo '{"status":"INCOMPLETE"}' >pins.json
cp "$contract" pins.v
cuts=()
for wire in "$@"; do [[ $wire =~ ^[a-zA-Z0-9_]+$ ]]; cuts+=("w:$wire"); done
cat >pins.ys <<YS
read_json primitive.json
cd sampled_loop
expose ${cuts[*]}
cd ..
write_verilog -noattr pin-observation.v
design -reset
read_verilog pin-observation.v pins.v
hierarchy -check -top $top
proc
flatten
async2sync
opt
check -assert
sat -seq 2 -set-at 1 reset 1 -prove-skip 1 -prove ok 1 -verify
sat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -show-inputs -show-outputs -dump_json pin-step-failure.json -verify
sat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove early 1 -falsify -dump_json early-output.json
YS
/usr/bin/time -f '%e %M %x' -o pin-proof.tsv timeout 1800 prlimit --as=8589934592 -- "$yosys" -Q -s pins.ys >pins.log
read -r primitive _ < <(sha256sum primitive.json)
read -r mapped _ < <(sha256sum mapped.v)
printf '{"status":"PASS","primitive_sha256":"%s","mapped_sha256":"%s","early_publication_mutant":"FAIL"}\n' "$primitive" "$mapped" >pins.json
