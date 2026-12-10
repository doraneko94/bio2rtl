#!/usr/bin/env bash
# Usage: firmware.sh EVALUATION_DIRECTORY [extra CMake arguments]
set -euo pipefail
out=$(realpath "$1")
shift
here=$(dirname "$(realpath "$0")")
for board in pico pico2; do
    for app in index alarm; do
        case "$app" in
            index) method='PWM sample strobe and full-speed PIO' ;;
            alarm) method='CPU sampled transfer with PWM wrap polling' ;;
        esac
        dir="$out/firmware/$board-$app"
        BENCH_METHOD="$method" bash "$here/../pico/build.sh" "$out/previous-final/$app/analysis" \
            "$board" "$dir" "$@" >"$out/fw-$board-$app.log" 2>&1
        picotool info -a "$dir/measure.uf2" >"$dir/uf2-info.log"
        grep -Eq "^[[:space:]]*pico_board:[[:space:]]+$board$" "$dir/uf2-info.log"
        test -s "$dir/measure.elf"
        sha256sum "$dir"/measure.{elf,uf2}
    done
done
