#!/usr/bin/env bash
set -euo pipefail
rtl=$(realpath "$1/rtl")
out=$(realpath -m "$2")
yosys=$(realpath "$(command -v "$3")")
period=$4
[[ $period =~ ^[0-9]+$ && $period -ge 2 && $period -le 65535 ]]
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
(cd "$rtl" && sha256sum -c <<'HASH'
40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  bio_bdma.sv
0b5b99c34f691969ae12fff4ea3c59d7fc0b965fa98fc83067eb35a64e7686a1  lib/icg.v
bb288cf6722db89f686318d0cfc73e88bc1eeb8931d73b04f9826931cfcd1dc3  pio_divider.v
HASH
)
cp "$rtl/pio_divider.v" "$fixture/cone.sv" .
sed -n '879,887p' "$rtl/bio_bdma.sv" | sed 's/    generate/    genvar m; generate/;s/for(genvar m = /for(m = /' >sync.svh
sed -n '868,870p' "$rtl/bio_bdma.sv" | sed 's/bio_gpio\[gp\]\.po/pad_data[gp]/;s/bio_gpio\[gp\]\.oe/pad_oe[gp]/;s/bio_gpio\[gp\]\.pi/pins[gp]/' >pin.svh
sed -n '1042,1048p' "$rtl/bio_bdma.sv" >mux.svh
sed -n '1920p' "$rtl/bio_bdma.sv" >coreport.svh
sed -n '965,1041p' "$rtl/bio_bdma.sv" >snap.svh
sed -n '695,702p' "$rtl/bio_bdma.sv" | sed 's/\[j\]//g' >stall.svh
sed -n '706,707p' "$rtl/bio_bdma.sv" | sed 's/\[j\]//g;s/penable;/enable;/' >wake.svh
sed -n '17,64p;107,121p' "$rtl/lib/icg.v" >icg.v
cat >proof.ys <<YS
read_verilog pio_divider.v
proc
cd pio_divider
expose w:div_counter w:div_int_r w:div_frac_r w:pen w:old_pen
cd ..
read_verilog -sv cone.sv
hierarchy -check -top sampling_cone -chparam PERIOD $period
proc
flatten
opt
check -assert
sat -seq 6 -set reset 0 -set-at 1 reset 1 -prove-skip 5 -prove invariant 1 -verify
sat -seq 2 -set reset 0 -set-at 1 invariant 1 -prove-skip 1 -prove invariant 1 -verify
sat -seq 2 -set reset 0 -set-at 1 invariant 1 -set-at 1 snaps_equal 1 -prove-skip 1 -prove snaps_equal 1 -verify
sat -seq 2 -set reset 0 -set-at 1 invariant 1 -prove-skip 1 -prove gate_equal 1 -verify
sat -seq 1 -set invariant 1 -set tick 1 -prove advanced_one_early 1 -falsify -dump_json wrong-phase.json
design -reset
read_verilog -DSIM icg.v
hierarchy -check -top ICG
proc
flatten
clk2fflogic
opt
sat -seq 3 -set SE 0 -set CK 0 -set-at 3 CK 1 -set EN 1 -prove-skip 2 -prove CKG 1 -verify
sat -seq 3 -set SE 0 -set CK 0 -set-at 3 CK 1 -set EN 0 -prove-skip 2 -prove CKG 0 -verify
YS
if ((period >= 4)); then
    # R is the effective divider reset. The pre-edge enable at R+2 is
    # distinct from regular captures starting at R+Q+3.
    sed '/^sat /,$d' proof.ys >restart.ys
    cat >>restart.ys <<'YS'
sat -seq 2 -set reset 0 -set-at 1 reset 1 -prove-skip 1 -prove observed_enable 0 -verify
sat -seq 3 -set reset 0 -set-at 1 reset 1 -prove-skip 2 -prove observed_enable 1 -verify
sat -seq 4 -set reset 0 -set-at 1 reset 1 -prove-skip 3 -prove observed_enable 0 -verify
sat -seq 5 -set reset 0 -set-at 1 reset 1 -prove-skip 4 -prove observed_enable 0 -verify
YS
    "$yosys" -Q -s restart.ys >restart.log
    restart=PASS
else
    restart=UNSUPPORTED
fi
/usr/bin/time -f '%e %M %x' -o resources.tsv timeout 1800 prlimit --as=8589934592 -- "$yosys" -Q -s proof.ys >proof.log
printf '{"status":"PASS","period":%d,"restart_pulse_sequence":"%s","phase":"official divider from reset; after alignment one enable per integer period","pins":"snapped input, pad value and OE induction from corresponding initialized state","nonstall_or_delayed_quantum_gate":"PASS","cpu_retirement_deadline":"NOT_TESTED","wrong_phase":"FAIL"}\n' "$period" "$restart" >result.json
