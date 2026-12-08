#!/usr/bin/env bash
# Prove the reset/clock overlap at the SFR crossing and the independent CPU strobes.
set -euo pipefail
rtl=$(realpath "$1/rtl")
scalar=$(realpath "$2")
out=$(realpath -m "$3")
yosys=$(realpath "$(command -v "$4")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
printf '{"status":"INCOMPLETE"}\n' >result.json
cd "$rtl"
sha256sum -c <<'HASH'
40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  bio_bdma.sv
bb288cf6722db89f686318d0cfc73e88bc1eeb8931d73b04f9826931cfcd1dc3  pio_divider.v
0b5b99c34f691969ae12fff4ea3c59d7fc0b965fa98fc83067eb35a64e7686a1  lib/icg.v
HASH
cd "$out"
slice() { sed -n "$1" "$rtl/bio_bdma.sv" | sed 's/\[j\]//g'; }
slice '447,449p;454p' >restart.svh
slice '695,702p' >stall.svh
slice '704,708p;1842,1849p' >synchronizers.svh
slice '1857,1863p' >divider.svh
slice '1867p' >gate_instance.svh
slice '1931p' >reset_pin.svh
cp "$rtl/pio_divider.v" "$fixture/start.sv" .
sed -n '17,64p;107,121p' "$rtl/lib/icg.v" >icg.v
cp "$scalar" cpu.json
cat >proof.ys <<'END'
read_json cpu.json
hierarchy -check -top control
sat -seq 1 -set rst 1 -prove ren1 0 -prove ren2 0 -prove wen 0 -prove resource_quiet 1 -verify
sat -seq 2 -set-at 1 rst 1 -prove-skip 1 -prove valid 0 -verify
design -reset
read_verilog -sv start.sv pio_divider.v
hierarchy -check -top clock_start
proc
flatten
opt
check -assert
END
# Steps denote values BEFORE a rising aclk. Commands below are SFR crossing
# signals, not assumed internal flop values. All incoming sequential state is free.
premises='-set reset_n 1 -set en 1 -set ctl_action_sync 0 -set-at 1 ctl_action_sync 1 -set divider 0 -set fraction 0 -set use_extclk 0'
for t in 9 10 11; do premises+=" -set-at $t restart 0"; done
# Synchronous divider restart alongside CPU restart. The pipeline tail (step
# 11) must still present reset and allow a clock, even with Quantum requested.
paired="$premises -set clkdiv_restart 1"
for t in 9 10 11; do paired+=" -set-at $t clkdiv_restart 0"; done
echo "sat -seq 11 -set restart 1 $paired -prove-skip 10 -prove core_reset 1 -prove core_runs 1 -prove gate_open 1 -verify" >>proof.ys
# If the divider keeps running, the gate also opens during the sustained request.
echo "sat -seq 8 -set restart 1 $premises -set clkdiv_restart 0 -prove-skip 3 -prove core_reset 1 -prove core_runs 1 -prove gate_open 1 -verify" >>proof.ys
cat >>proof.ys <<'END'
# In run mode the enable is inductive in the absence of further host actions.
sat -seq 2 -set reset_n 1 -set ctl_action_sync 0 -set-at 1 core_runs 1 -prove-skip 1 -prove core_runs 1 -verify
sat -seq 2 -set reset_n 1 -set ctl_action_sync 0 -set-at 1 core_runs 0 -prove-skip 1 -prove core_runs 0 -prove gate_open 0 -verify
# After the restart pipeline drains, every eligible edge is passed. This is a
# suffix property from arbitrary state, hence applies to any later four edges
# satisfying the same premises, including arbitrary raw Quantum reads.
sat -seq 4 -set-at 1 core_runs 1 -set reset_n 1 -set ctl_action_sync 0 -set restart 0 -set clkdiv_restart 0 -set use_extclk 0 -set divider 0 -set fraction 0 -set cpu_reads 0 -set cpu_writes 0 -set cpu_event 0 -prove-skip 3 -prove gate_open 1 -prove core_reset 0 -verify
design -reset
read_verilog -DSIM icg.v
hierarchy -check -top ICG
proc
flatten
clk2fflogic
opt
sat -seq 3 -set SE 0 -set CK 0 -set-at 3 CK 1 -set EN 1 -prove-skip 2 -prove CKG 1 -verify
sat -seq 3 -set SE 0 -set CK 0 -set-at 3 CK 1 -set EN 0 -prove-skip 2 -prove CKG 0 -verify
END
/usr/bin/time -f '%e %M %x' -o proof.tsv timeout 120 prlimit --as=4294967296 -- "$yosys" -Q -s proof.ys >proof.log
echo '{"status":"PASS","scope":"Digital reset/clock overlap from specified SFR crossing waveform, internal bypass divider, arbitrary prior flops and raw Quantum request. Does not prove generation of this waveform by APB, initial memory responses or progress of a running program."}' >result.json
