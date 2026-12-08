#!/usr/bin/env bash
# Collect a positive witness in the same run as the complete readback and start.
set -euo pipefail
rtl=$(realpath "$1")
objects=$(realpath "$2")
image=$(realpath "$3")
transfers=$(realpath "$4")
out=$(realpath -m "$5")
program=$(realpath "$6")
checker=$(realpath "$7")
case ${8:-} in
    '') export BIO2RTL_PREFIX_RETAIN_DIVIDER=0 ;;
    --retain-divider) export BIO2RTL_PREFIX_RETAIN_DIVIDER=1 ;;
    *) exit 2 ;;
esac
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
test "$(git -C "$rtl" rev-parse HEAD)" = 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git -C "$rtl" diff --quiet HEAD -- rtl rtl.f sim/sim_main.cpp
sed 's/    void half_step() {/    std::function<void(Sim\&)> before_half, after_half;\
    void half_step() { if (before_half) before_half(*this);/; /void half_step()/,/^    }/s/^        eval_dump();/        eval_dump(); if (after_half) after_half(*this);/' "$rtl/sim/sim_main.cpp" >observe_driver.hpp
grep -Fq 'eval_dump(); if (after_half)' observe_driver.hpp
vr=$(sed -n 's/^VERILATOR_ROOT = //p' "$objects/Vbio_bdma_wrapper.mk")
c++ -std=c++17 -O2 -I. -I"$objects" -I"$rtl/sim" -I"$vr/include" -I"$vr/include/vltstd" \
    "$fixture/prefix.cpp" "$objects/Vbio_bdma_wrapper__ALL.a" "$objects/verilated.o" \
    "$objects/verilated_fst_c.o" "$objects/verilated_threads.o" -lz -pthread -o observe
cp "$program/"{program.bin,program.dis} .
export BIO2RTL_PREFIX_TRANSFERS="$transfers"
echo '{"status":"INCOMPLETE"}' >transactions.json
/usr/bin/time -f '%e %M %x' -o resources.tsv "$checker" "$(basename "$program")" "$out/observe" --imem "$image" >transactions.tmp
mv transactions.tmp transactions.json
sha256sum "$image" "$transfers/handshake/result.json" >inputs.sha256
