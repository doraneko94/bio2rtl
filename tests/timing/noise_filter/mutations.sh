#!/usr/bin/env bash
set -eu
dest=$(realpath "$1")
for mutation in inverted early_sample; do
    variant=three
    if [[ $mutation == early_sample ]]; then variant=sixteen; fi
    (
        positive="$dest/$variant"
        mkdir -p "$dest/$mutation"
        cd "$dest/$mutation"
        cp "$positive/cycle_verification"/{cells.sv,cycle_check.sv,cycle_netlist.cpp,half_clock.txt} .
        if [[ $mutation == inverted ]]; then
            sed 's/\.Q(CLEAN), .QB(filter_nout)/.Q(filter_nout), .QB(CLEAN)/' "$positive/noise_filter.structural.v" >mutant.v
        else
            sed 's/\.D(filter_sync0), .Q(filter_sync1)/.D(RAW), .Q(filter_sync1)/' "$positive/noise_filter.structural.v" >mutant.v
        fi
        if cmp -s mutant.v "$positive/noise_filter.structural.v"; then exit 1; fi
        "${VERILATOR:-verilator}" --cc --exe --build --savable -j 4 --top-module cycle_check \
            --no-timing -Wno-PINMISSING -Wno-TIMESCALEMOD cells.sv mutant.v cycle_check.sv cycle_netlist.cpp >build.log 2>&1
        rc=0
        obj_dir/Vcycle_check 2 >mutation.log 2>&1 || rc=$?
        [[ $rc == 1 ]]
        rg -q '^FAIL [0-9]+ [0-9]+ [01] [0-3] [0-3] history ' mutation.log
    )
done
