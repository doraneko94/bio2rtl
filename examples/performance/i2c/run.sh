#!/usr/bin/env bash
# Arguments are the unmodified stock Verilator object directory and a deployed ULX3S I2C project.
set -euo pipefail
obj=$(realpath "$1")
board=$(realpath "$2")
out=$(realpath -m "$3")
mkdir -p "$out"
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
peer="$root/tests/timing/multiple_gpio"
bash "$root/tools/bio_reference/composition/build_observer.sh" "$BIO_SIM" "$obj" "$peer/i2c_peer.cpp" "$out/official"
verilator --cc --exe --build -j 2 -Wno-fatal --top-module pin_probe --Mdir "$out/gate" -CFLAGS "-I$peer -I$obj/../sim" "$here/pin_probe.sv" "$board/ulx3s-85/top.sv" "$board/core.sv" "$here/peer.cpp" >"$out/build.log" 2>&1
for rate in 10000 20000 40000 50000 75000 100000 200000 400000; do
  for mhz in 25 100; do "$out/official/observe" "$board/program.bin" "$mhz" "$rate" "$out/bio-$mhz-$rate.json"; done
  for phase in 0 7; do
    "$out/official/observe" "$board/program.bin" 700 "$rate" "$out/bio-700-q2-phase$phase-$rate.json" 2 "$phase"
  done
  "$out/gate/Vpin_probe" "$rate" "$out/fpga-25-$rate.json"
done
