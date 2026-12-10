#!/usr/bin/env bash
set -eu
upstream=$(realpath "$1")
driver=$(realpath "$(dirname "$0")/state_bridge.cpp")
mkdir -p "$2"
objects=$(realpath "$2")
cd "$upstream"
test "$(git rev-parse HEAD)" = 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git diff --quiet HEAD -- rtl sim/sim_main.cpp rtl.f
# The checkpoint projection depends on these exact RTL consumers and clock driver.
sha256sum -c <<'HASHES'
5398b31e94471c9b9431c328791be922b10e1ba2cce51f0cd81740aaba73c25b  rtl.f
40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  rtl/bio_bdma.sv
bb288cf6722db89f686318d0cfc73e88bc1eeb8931d73b04f9826931cfcd1dc3  rtl/pio_divider.v
e6429e05c7e4e0914d6c577d38c67cdc04b393f5bc6fddb535ab651234f80b6a  rtl/picorv32.v
0b5b99c34f691969ae12fff4ea3c59d7fc0b965fa98fc83067eb35a64e7686a1  rtl/lib/icg.v
bad4330c3d0f62c2f35b7d829e8d350b5fe7fb9cff2902c900fa26542299fd56  rtl/lib/apb_sfr.sv
1f19fd8d2ac098d7ced4166f166693d06d974ad01dbac0fa0869be1633ecab02  rtl/lib/template.sv
6b444274f2bb9c3255eb0a6450e47729b9ce7f699ce9523eae83f0adcfb06126  sim/sim_main.cpp
HASHES
# Insert a read-only host-port observer in the pinned driver. The official RTL,
# clock edges, APB transactions and reset procedure are compiled unchanged.
sed 's/    void half_step() {/    std::function<void(Sim\&)> before_half;\
    void half_step() { if (before_half) before_half(*this);/' sim/sim_main.cpp > "$objects/bio_observed_driver.hpp"
"${VERILATOR:-verilator}" --cc --exe --build -j 4 --trace-fst --savable --assert -MAKEFLAGS OPT_SLOW=-O2 \
    --timescale-override 1ps/1ps --top-module bio_bdma_wrapper +define+SIM \
    +define+USE_OSS_BRIDGE -Wno-fatal -Wno-BLKANDNBLK -Wno-WIDTH -Wno-COMBDLY \
    -Wno-CASEINCOMPLETE --no-timing -Wno-UNOPTFLAT -Wno-TIMESCALEMOD -Wno-STMTDLY \
    -f rtl.f "$driver" --CFLAGS "-std=c++17 -pthread -I$upstream/sim" --LDFLAGS "-pthread" \
    -Mdir "$objects" -o bio-state-bridge
