#!/usr/bin/env bash
# Run a frozen suite with the supplied binary. External tools are test-only.
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
suite=$(realpath "${1:?suite directory}")
inputs=$(realpath "${2:?frozen inputs directory}")
cli=$(realpath "${3:?bio2rtl executable}")
assembler=$(realpath "${4:?pioasm}")
yosys=$(realpath "${5:?yosys}")
cd "$root"
python3 tests/spec/decomposition/run.py "$cli" "$inputs" --suite "$suite" --cpu-paths
python3 tests/spec/circuits/exercise.py "$suite" "$inputs" "$inputs/emulation" "$assembler"
for dir in "$inputs"/[0-9]*/analysis; do
    if test -f "$dir/sampled-circuits.sv"; then
        python3 tests/spec/circuits/prove.py "$yosys" "$dir"
        python3 tests/spec/circuits/prove_pio.py "$dir" "$dir/worker-proofs" "$assembler" "$yosys"
    fi
done
