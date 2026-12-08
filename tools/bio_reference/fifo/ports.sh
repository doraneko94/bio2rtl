#!/usr/bin/env bash
set -euo pipefail
rtl=$(realpath "$1/rtl/bio_bdma.sv")
out=$(realpath -m "$2")
yosys=$(realpath "$(command -v "$3")")
here=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' > result.json
echo "40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  $rtl" | sha256sum -c
# Same pinned module boundary and parser adapter used by gpio_writes/check.sh.
sed -n '2001,2032p;2034,2263p' "$rtl" | sed 's/for(genvar i = /for(i = /;s/^    generate/    genvar i; generate/' >regs.sv
cp "$here/ports.sv" .
cat > ports.ys <<'YS'
read_verilog -sv regs.sv ports.sv
hierarchy -check -top fifo_ports
proc
flatten
memory
opt
async2sync
opt_clean
sat -seq 1 -prove ok 1 -verify
YS
/usr/bin/time -f '%e %M %x' -o proof.tsv "$yosys" -Q -s ports.ys >proof.log
sed 's/regfifo_rdata_2(bank_data\[95:64\])/regfifo_rdata_2(bank_data[63:32])/' ports.sv >wrong-bank.sv
sed -e 's/regs.sv ports.sv/regs.sv wrong-bank.sv/' -e 's/-verify/-falsify -show-inputs -dump_json wrong-bank.json/' ports.ys >fault.ys
"$yosys" -Q -s fault.ys >fault.log
test -s wrong-bank.json
echo '{"status":"PASS","address_bits":6,"data_bits_per_bank":32,"banks":4,"scope":"All register bus addresses, enables, write payloads and independent bank data. If both read addresses select the same bank the second enable wins. No retirement or APB arbitration assumption.","wrong_bank":"SAT"}' >result.json
