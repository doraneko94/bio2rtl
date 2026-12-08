#!/usr/bin/env bash
set -eu
# Usage: bash build_reference.sh PATH/TO/bio-sim BUILD-DIR
upstream=$(realpath "$1")
driver=$(realpath "$(dirname "$0")/pin_trace.cpp")
mkdir -p "$2"
objects=$(realpath "$2")
cd "$upstream"
"${VERILATOR:-verilator}" --cc --exe --build -j 4 --trace-fst --assert \
    --timescale-override 1ps/1ps --top-module bio_bdma_wrapper +define+SIM \
    +define+USE_OSS_BRIDGE -Wno-fatal -Wno-BLKANDNBLK -Wno-WIDTH -Wno-COMBDLY \
    -Wno-CASEINCOMPLETE --no-timing -Wno-UNOPTFLAT -Wno-TIMESCALEMOD -Wno-STMTDLY \
    -f rtl.f "$driver" --CFLAGS "-std=c++17 -pthread -I$upstream/sim" --LDFLAGS "-pthread" \
    -Mdir "$objects" -o bio-pin-trace
