#!/usr/bin/env bash
set -euo pipefail
witness=$(realpath "$1")
shift
rtl=$(realpath "$1")
obj=$(realpath "$2")
out=$(realpath "$3")
physical=$(realpath "${4:-$out/published/sampled_proof.json}")
test "$(git -C "$rtl" rev-parse HEAD)" = 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git -C "$rtl" diff --quiet HEAD -- rtl rtl.f sim/sim_main.cpp
vr=$(sed -n 's/^VERILATOR_ROOT = //p' "$obj/Vbio_bdma_wrapper.mk")
runtime=("$obj/verilated.o" "$obj/verilated_fst_c.o" "$obj/verilated_threads.o")
if test -f "$obj/verilated_save.o"; then runtime+=("$obj/verilated_save.o"); fi
c++ -std=c++17 -O2 -I"$rtl/sim" -I"$obj/../sim" -I"$obj" -I"$vr/include" -I"$vr/include/vltstd" "$witness" \
    "$obj/Vbio_bdma_wrapper__ALL.a" "${runtime[@]}" -lz -pthread -o "$out/replay"
cd "$out"
echo '{"status":"INCOMPLETE"}' >official.json
/usr/bin/time -f '%e %M %x' -o official.tsv ./replay imem.bin official.json "$physical" >official.log
