#!/usr/bin/env bash
set -euo pipefail
rtl=$(realpath "$1/rtl")
out=$(realpath -m "$2")
yosys=$(realpath "$(command -v "$3")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
(cd "$rtl" && sha256sum -c <<'HASH'
40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  bio_bdma.sv
e6429e05c7e4e0914d6c577d38c67cdc04b393f5bc6fddb535ab651234f80b6a  picorv32.v
HASH
)
sed -n '870p' "$rtl/bio_bdma.sv" | sed 's/bio_gpio\[gp\]\.pi/pins[gp]/' >input_pad.svh
sed -n '879,887p' "$rtl/bio_bdma.sv" | sed 's/    generate/    genvar m; generate/;s/for(genvar m = /for(m = /' >sync.svh
sed -n '1042,1048p' "$rtl/bio_bdma.sv" >snap.svh
sed -n '1920p' "$rtl/bio_bdma.sv" >core_connection.svh
sed -n '1448p' "$rtl/picorv32.v" >reg_connection.svh
sed -n '2034,2263p' "$rtl/bio_bdma.sv" >regs.sv
cp "$fixture/read.sv" .
cat >proof.ys <<'YS'
read_verilog -sv regs.sv read.sv
hierarchy -check -top gpio_read
proc
flatten
memory
async2sync
opt
# The unused address in the 15-entry GPR array remains arbitrary.
setundef -undriven -expose -undef
check -assert
YS
# At the third observation two ACLK edges have occurred. Every possible
# starting flop value is free, so the same proof applies to any later window.
args='-seq 3 -set-at 3 snap_input_to_quantum 0 -prove-skip 2'
echo "sat $args -set-at 3 ra 21 -prove a_ok 1 -verify" >>proof.ys
echo "sat $args -set-at 3 rb 21 -prove b_ok 1 -verify" >>proof.ys
/usr/bin/time -f '%e %M %x' -o proof.tsv timeout 120 "$yosys" -Q -s proof.ys >proof.log
# An observation one ACLK too recent must disagree on some changing input.
sed 's/: gpio_in_sync1\[m\]/: gpio_in_sync0[m]/' sync.svh >wrong.svh
cmp -s sync.svh wrong.svh && exit 1
sed 's/"sync.svh"/"wrong.svh"/' read.sv >wrong.sv
sed '/^sat /d;s/regs.sv read.sv/regs.sv wrong.sv/' proof.ys >wrong.ys
echo "sat $args -set-at 3 ra 21 -set sync_bypass 0 -prove a_ok 1 -falsify" >>wrong.ys
timeout 120 "$yosys" -Q -s wrong.ys >wrong.log
grep -Fq 'model found: FAIL' wrong.log
echo '{"status":"PASS","bits":32,"ports":[1,2],"scope":"Digital pad at each ACLK through inverter, synchronization, unsnapped mux and both official x21 operand ports. All initial flop values and all sampled pad vectors. With bypass=0 the operand is the vector two ACLK observations earlier. Does not establish polling progress, I/O startup or physical CDC.","wrong_sample_age":"FAIL"}' >result.json
