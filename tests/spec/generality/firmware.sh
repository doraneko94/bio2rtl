#!/usr/bin/env bash
# Build both board families. OUT contains the reports from the development suites.
set -euo pipefail
out=$(realpath "${1:?usage: firmware.sh OUT [extra CMake settings]}")
shift
here=$(dirname "$(realpath "$0")")
for board in pico pico2; do
    for fixture in nine_workers window meter trigger encoder_pwm complementary; do
        case "$fixture" in
            nine_workers) model="Synchronous PWM output and PWM-strobed PIO"; report=variants/nine_workers;;
            window) model="PWM sample strobe and full-speed PIO"; report=variants/window;;
            meter) model="CPU sampled transfer with PWM wrap polling"; report=meter;;
            trigger) model="PWM sample strobe and full-speed PIO"; report=practical/trigger/analysis;;
            encoder_pwm) model="CPU sampled transfer with PWM wrap polling"; report=practical/encoder_pwm/analysis;;
            complementary) model="Synchronized hardware PWM slices"; report=practical/complementary/analysis;;
        esac
        BENCH_METHOD="$model" bash "$here/../pico/build.sh" "$out/$report" "$board" \
            "$out/firmware/$board-$fixture" "$@" >"$out/fw-$board-$fixture.log" 2>&1
        test -s "$out/firmware/$board-$fixture/measure.elf"
        test -s "$out/firmware/$board-$fixture/measure.uf2"
        picotool info -a "$out/firmware/$board-$fixture/measure.uf2" >"$out/firmware/$board-$fixture/uf2-info.log"
        grep -Eq "^[[:space:]]*pico_board:[[:space:]]+$board$" "$out/firmware/$board-$fixture/uf2-info.log"
        echo "$board/$fixture ELF and UF2"
    done
done
