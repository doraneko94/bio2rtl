#!/usr/bin/env bash
# Independent handwritten core and generated core, before physical I/O support.
set -euo pipefail
build=$(realpath "$1")
pins=$(realpath "$2")
yosys=$(realpath "$3")
inventory=$(realpath "$4")
map="$build/published/sampled_logic/map"
out="$build/hand-area"
mkdir -p "$out"
cd "$out"
cp "$pins" reference.v
cp "$map/"{cells.v,map.v} .
cat >hand.ys <<'YS'
read_verilog -DHAND_REFERENCE reference.v
synth -flatten -noabc -top hand_reference
check -assert
write_json primitive.json
read_verilog -lib cells.v
techmap -map map.v
clean
check -assert
write_json technology.json
YS
/usr/bin/time -f '%e %M %x' -o resources.tsv "$yosys" -Q -s hand.ys >hand.log
"$inventory" "$map/technology.json" sampled_loop technology.json hand_reference "$build/published/sampled_proof.json" >comparison.json
