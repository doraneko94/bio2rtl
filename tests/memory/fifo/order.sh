#!/usr/bin/env bash
# An arbitrary queue rank observes all 32 data bits at any live position.
set -euo pipefail
out=$(realpath -m "$1")
yosys=$(realpath "$(command -v "$2")")
here=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
cp "$here/pins.v" ring.v
cat >order.ys <<'YS'
read_verilog -DQUEUE_ORDER ring.v
hierarchy -check -top fifo_order
proc
memory
flatten
async2sync
opt
check -assert
sat -seq 2 -set-at 1 reset 1 -prove-skip 1 -prove tracked 1 -verify
sat -seq 2 -set-at 1 valid 1 -prove-skip 1 -prove tracked 1 -verify
sat -seq 2 -set-at 1 valid 1 -prove-skip 1 -prove wrong 1 -falsify -dump_json wrong-rank.json
YS
/usr/bin/time -f '%e %M %x' -o proof.tsv timeout 1800 "$yosys" -Q -s order.ys >proof.log
