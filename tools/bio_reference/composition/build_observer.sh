#!/usr/bin/env bash
# Add observation callbacks around stock simulator evaluations. RTL is unchanged.
set -euo pipefail
rtl=$(realpath "$1")
objects=$(realpath "$2")
source=$(realpath "$3")
out=$(realpath -m "$4")
mkdir -p "$out"
cd "$out"
test "$(git -C "$rtl" rev-parse HEAD)" = 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git -C "$rtl" diff --quiet HEAD -- rtl rtl.f sim/sim_main.cpp
sed 's/    void half_step() {/    std::function<void(Sim\&)> before_half, after_half;\
    void half_step() { if (before_half) before_half(*this);/; /void half_step()/,/^    }/s/^        eval_dump();/        eval_dump(); if (after_half) after_half(*this);/' "$rtl/sim/sim_main.cpp" >observe_driver.hpp
grep -Fq 'eval_dump(); if (after_half)' observe_driver.hpp
vr=$(sed -n 's/^VERILATOR_ROOT = //p' "$objects/Vbio_bdma_wrapper.mk")
runtime=("$objects/verilated_fst_c.o" "$objects/verilated_threads.o")
if [[ -f "$objects/verilated_save.o" ]]; then runtime+=("$objects/verilated_save.o"); fi
c++ -std=c++17 -O2 -I. -I"$objects" -I"$rtl/sim" -I"$objects/../sim" -I"$vr/include" -I"$vr/include/vltstd" \
    "$source" "$objects/Vbio_bdma_wrapper__ALL.a" "$objects/verilated.o" \
    "${runtime[@]}" -lz -pthread -o observe
