#!/usr/bin/env bash
# Build all three implementations from one serial report; no probe is attached.
set -eu
report=$(realpath "${1:?serial analysis directory}")
out=$(realpath -m "${2:?output directory}")
shift 2
for board in pico pico2; do
    for mode in cpu mixed packed; do
        method='Sampled circuit partition'
        case "$mode" in
            cpu) method='CPU sampled transfer with PWM wrap polling'; partition='' ;;
            mixed) partition='INTERP + PIO' ;;
            packed) partition='packed PIO' ;;
        esac
        BENCH_METHOD="$method" BENCH_PARTITION="$partition" bash tests/spec/pico/build.sh \
            "$report" "$board" "$out/$board-$mode" "$@"
    done
done
python3 tests/spec/circuits/linked.py "$out"
