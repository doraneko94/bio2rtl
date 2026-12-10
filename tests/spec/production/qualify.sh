#!/usr/bin/env bash
# Existing frozen test listings, optional SDK and vendor packs. Pass absolute or relative paths.
set -euo pipefail
cli=$(realpath "$1")
inputs=$(realpath "$2")
out=$(realpath -m "$3")
mkdir -p "$out"
for spec in hold:development/2/program.dis hold6:independent/1/program.dis serial:development/8/program.dis vote:development/1/program.dis pwm:practical/variable_duty/program.dis parallel:variants/parallel.dis pulse:variants/trigger_pulse.dis meter:meter-input/meter.dis tally:held-out/5/program.dis; do
    name=${spec%%:*}
    port_args=()
    if [[ $# -ge 4 ]]; then port_args=(--port-packs "$4"); fi
    "$cli" spec "$inputs/${spec#*:}" --pico-service --cpu-paths "${port_args[@]}" -o "$out/$name"
done
python3 tests/spec/production/packages.py "${BIO2RTL_PROOF_YOSYS:-$(command -v yosys)}" "$out/hold" "$out/hold6" "$out/vote" "$out/serial" "$out/pwm" "$out/parallel"
bash tests/spec/cover/serial-firmware.sh "$out/serial" "$out/firmware"
for board in pico pico2; do
    for case in meter hold6 parallel hold pulse serial tally; do
        dir="$out/$case/service-$board"
        cmake -S "$dir" -B "$out/bench/$case-$board" -G Ninja "-DPICO_BOARD=$board" -DBIO_TRACE_SAMPLES=ON -DCMAKE_BUILD_TYPE=Release
        cmake --build "$out/bench/$case-$board" --target service --parallel 4
    done
    capture=$(python3 - "$out/hold6/report.json" "$board" <<'PYGEN'
import json, sys
board = {"pico":"RP2040","pico2":"RP2350A"}[sys.argv[2]]
cs=json.load(open(sys.argv[1]))["allocation"]["configurations"]
print(next(c["pico_sdk_startup_c"] for c in cs if c.get("pico_sdk_startup_c","").startswith("capture-") and c["devices"]=={board:1}))
PYGEN
)
    cmake -S tests/spec/pico -B "$out/bench/hold6-pwm-$board" -G Ninja -DPICO_BOARD="$board" \
        -DALLOCATION_C="$out/hold6/$capture" -DSAMPLE_DIV=2 -DSAMPLE_COUNTS=60000
    cmake --build "$out/bench/hold6-pwm-$board" --target measure --parallel 4
    bash tests/spec/production/trace-mixed.sh "$out/serial" "$out/bench/packed-$board" "$board"
done
for case in meter hold6 parallel hold pulse serial tally; do
    sample_ns=$(python3 - "$out/$case/report.json" <<'PY'
import json, sys
services = json.load(open(sys.argv[1]))["allocation"]["linked_services"]
rate = next(s["settings"]["configured_sample_hz"] for s in services if s["board"] == "pico")
period, remainder = divmod(1_000_000_000 * rate["denominator"], rate["numerator"])
if remainder:
    raise ValueError("Stimulus CSV requires an integer nanosecond sample period")
print(period)
PY
)
    python3 tests/spec/production/bench.py stimulus "$case" "$out/bench/$case.csv" --sample-ns "$sample_ns"
done
python3 tests/spec/production/check.py "$out" "$cli" "$inputs/independent/1/program.dis"
if [[ $# -ge 4 ]]; then
    python3 tests/spec/production/comparison.py "$out" "$out/summary.json"
    cohorts="$out/selection-inputs"
    mkdir -p "$cohorts"
    tar -xJf docs/baseline/bio2spec-cover-evidence.tar.xz -C "$cohorts" --wildcards 'independent/*/program.dis' 'held-out/*/program.dis' 'development/*/program.dis'
    python3 tests/spec/production/frequency_selection.py "$out" "$cli" "$cohorts/independent" "$out/frequency-summary.json" --cohort "$cohorts/held-out" --cohort "$cohorts/development"
fi
