#!/usr/bin/env bash
# Build an additional small driver against the identical pinned official model.
set -euo pipefail
upstream=$(realpath "$1")
objects=$(realpath "$2")
inputs=$(realpath "$3")
dir=$(realpath -m "$4")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$dir"
cd "$dir"
echo '{"status":"INCOMPLETE"}' >result.json
test "$(git -C "$upstream" rev-parse HEAD)" = 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git -C "$upstream" diff --quiet HEAD -- rtl rtl.f sim/sim_main.cpp
verilator_root=$(sed -n 's/^VERILATOR_ROOT = //p' "$objects/Vbio_bdma_wrapper.mk")
sed 's/    void half_step() {/    std::function<void(Sim\&)> before_half, after_half;\
    void half_step() { if (before_half) before_half(*this);/; /void half_step()/,/^    }/s/^        eval_dump();/        eval_dump(); if (after_half) after_half(*this);/' "$upstream/sim/sim_main.cpp" >park_driver.hpp
grep -F 'eval_dump(); if (after_half)' park_driver.hpp >/dev/null
c++ -std=c++17 -O2 -I"$dir" -I"$objects" -I"$upstream/sim" -I"$verilator_root/include" -I"$verilator_root/include/vltstd" \
    "$fixture/startup.cpp" "$objects/Vbio_bdma_wrapper__ALL.a" "$objects/verilated.o" "$objects/verilated_fst_c.o" "$objects/verilated_threads.o" -lz -pthread -o observe
for program in count32 count64 count4x8 shift32 crc32; do
    mkdir -p "$program"
    image="$inputs/$program/program.bin"
    sha256sum "$image" >"$program/firmware.sha256"
    for state in default quiet pending; do
        ./observe "$image" "$state" >"$program/$state.log"
    done
    grep -Fx 'OBS 0 0 1ff0000 0' "$program/default.log" >/dev/null
    grep -Fx 'OBS 0 0 1ff0000 0' "$program/quiet.log" >/dev/null
    grep -Fx 'OBS 64 24 1ff0004 0' "$program/pending.log" >/dev/null
done
echo '{"status":"FAIL","property":"Pins independent of the power-on state of core 1 under the standard core-0-only reset/load/start sequence","programs":5,"quiet_and_pending_share_same_gpio_mask":"ffffffff","differing_direction_bit":2,"host_request":0,"post_start_cycles":1024,"two_state_default_direction":"01ff0000","pending_core1_write_direction":"01ff0004"}' >result.json
