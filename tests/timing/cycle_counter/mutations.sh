#!/usr/bin/env bash
set -eu
dest=$(realpath "$1")
positive="$dest/sync2"
for mutation in inverted ignore_reset; do
    dir="$dest/$mutation"
    mkdir -p "$dir"
    cp "$positive"/cycle_verification/{cells.sv,half_clock.txt,cycle_netlist.cpp,cycle_check.sv} "$dir/"
    cp "$positive/clocked_counter.structural.v" "$dir/mutant.v"
    if [[ $mutation == inverted ]]; then
        sed -i 's/\.Q(LATCH), .QB(cycle_nLATCH)/.Q(cycle_nLATCH), .QB(LATCH)/' "$dir/mutant.v"
        ! cmp -s "$dir/mutant.v" "$positive/clocked_counter.structural.v" || exit 1
    else
        sed -i "s/\.bio_reset(chip_reset)/.bio_reset(1'b0)/" "$dir/cycle_check.sv"
        ! cmp -s "$dir/cycle_check.sv" "$positive/cycle_verification/cycle_check.sv" || exit 1
    fi
    (
        cd "$dir"
        "${VERILATOR:-verilator}" --cc --exe --build --savable -j 4 --top-module cycle_check \
            --no-timing -Wno-PINMISSING -Wno-TIMESCALEMOD cells.sv mutant.v cycle_check.sv cycle_netlist.cpp >build.log 2>&1
        rc=0
        obj_dir/Vcycle_check >mutation.log 2>&1 || rc=$?
        [[ $rc == 1 ]]
        rg -q '^FAIL [0-9]+ [0-9]+ [0-3] [0-3] [0-3] history [0-3]' mutation.log
    )
done
