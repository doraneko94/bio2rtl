#!/usr/bin/env bash
# Compare the compiler's actual GPIO write rules with pinned official register/pad logic.
set -euo pipefail
rtl=$(realpath "$1/rtl/bio_bdma.sv")
rules=$(realpath "$2")
dir=$(realpath -m "$3")
yosys=$(realpath "$(command -v "$4")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$dir"
cd "$dir"
echo '{"status":"INCOMPLETE"}' >result.json
echo "40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  $rtl" | sha256sum -c
# Boundaries refer to the checked byte image. Expose mask as a read-only proof port.
sed -n '889,1009p' "$rtl" | sed 's/for(genvar g = /for(g = /;s/^    generate/    genvar g; generate/' >aggregation.sv
sed -n '1985,1999p' "$rtl" >priority.sv
sed -n '2001,2032p;2034,2263p' "$rtl" | sed '/input \[31:0\]        regfifo_rdata_0,/i\    output [31:0] mask_observed, output [479:0] gpr_observed,' |
    sed '/logic \[31:0\] gpio_mask;/a\    assign mask_observed=gpio_mask; genvar gr; generate for (gr=1;gr<=15;gr=gr+1) begin assign gpr_observed[(gr-1)*32+:32]=regs[15-gr]; end endgenerate' |
    sed 's/for(genvar i = /for(i = /;s/^    generate/    genvar i; generate/' >regs.sv
# Yosys 0.9 cannot parse unpacked array ports. Check the specialization's
# entire combinational domain (16 strobes x 16 payloads) in official SV.
sed 's/\[DATAW-1:0\]   data_in\[LEVELS\]/[0:LEVELS-1] data_in/' priority.sv | sed 's/    always_comb begin/    integer i; always_comb begin/;s/for(int i/for(i/' >packed.sv
sed 's/module priority_demux/module packed_demux/' packed.sv >packed_named.sv
"${VERILATOR:-verilator}" --cc --exe --build -j 2 -Wno-fatal --top-module adapter \
    priority.sv packed_named.sv "$fixture/adapter.sv" "$fixture/adapter.cpp" >adapter-build.log 2>&1
obj_dir/Vadapter
cp "$rules" rules.v
cp "$fixture/refine.sv" refine.sv
cat >proof.ys <<'END'
read_verilog -sv regs.sv packed.sv rules.v refine.sv
hierarchy -check -top refinement
proc
flatten
memory
opt
async2sync
# Unimplemented slot 15 of the official 15-word GPR array is arbitrary.
setundef -undriven -expose -undef
opt_clean
check -assert
sat -seq 2 -set-at 1 reset_n 0 -set-at 2 reset_n 0 -prove-skip 1 -prove state_equal 1 -verify
sat -seq 2 -set-at 1 state_equal 1 -prove-skip 1 -prove state_equal 1 -verify
sat -seq 1 -prove quiet 1 -prove read_ok 1 -prove gpr_read_ok 1 -verify
sat -seq 2 -prove-skip 1 -prove gpr_write_ok 1 -verify
END
/usr/bin/time -o proof.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- "$yosys" -Q -s proof.ys >proof.log
# Changing the polarity of a real core clear breaks the inductive step.
sed 's/gpio_clr = gpio_mask \& ~wdata/gpio_clr = gpio_mask \& wdata/' regs.sv >mutated.sv
sed -e 's/regs.sv/mutated.sv/' -e '/sat -seq/!b' -e '/-set-at 1 state_equal/!d' \
    -e 's/-verify/-falsify -show-inputs -dump_json faulty-clear.json/' proof.ys >fault.ys
"$yosys" -Q -s fault.ys >fault.log
test -s faulty-clear.json
# Change a real register-file destination and require a sequential counterexample.
sed 's/regs\[~waddr\[3:0\]\] <= wdata/regs[waddr[3:0]] <= wdata/' regs.sv >gpr-mutant.sv
sed -e 's/regs.sv/gpr-mutant.sv/' -e '/^sat /{ /-prove gpr_write_ok/!d; s/-verify/-falsify -show wen -show addr -show value -dump_json faulty-gpr.json/; }' proof.ys >gpr-fault.ys
"$yosys" -Q -s gpr-fault.ys >gpr-fault.log
test -s faulty-gpr.json
echo '{"status":"PASS","scope":"Single active register bus to masked GPIO data, direction, mask and delayed publication. Arbitrary writes and resets at sampled edges. Two read ports for GPIO and mask. Other cores have no valid GPIO writes, snap and inversions off. Does not prove CPU retirement, host configuration, inactive-core valid signals or whole-program equivalence.","gpr_words":15,"gpr_read_ports":2,"gpr_write_and_hold":"PASS","gpr_mutant":"wrong physical destination detected","adapter_combinations":256,"mutant":"clear polarity detected"}' >result.json
