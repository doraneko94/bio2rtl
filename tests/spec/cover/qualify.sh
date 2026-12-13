#!/usr/bin/env bash
# Recompile the frozen image set and run the same selection and pin checks.
set -eu
suite=tests/spec/cover/independent
out=$(realpath -m "${1:?output directory}")
cli=$(realpath "${2:?bio2rtl binary}")
asm=$(realpath "${3:?pioasm binary}")
yosys=$(realpath "${4:?Yosys binary}")
rtl=$(realpath "${5:?pinned bio-sim checkout}")
obj=$(realpath "${6:?Verilated bio-sim pad oracle object directory}")
freeze=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["recognizer"])' "$suite/manifest.json")
python3 tests/spec/decomposition/freeze.py "$out" "$suite/manifest.json" --recognizer "$freeze" --suite "$suite"
bash tests/spec/circuits/qualify.sh "$suite" "$out" "$cli" "$asm" "$yosys"
python3 tests/spec/cover/check_cover.py "$yosys" "$out"/[0-9]*/analysis
python3 tests/spec/circuits/prove_nets.py "$yosys" "$out"/[0-9]*/analysis
python3 tests/spec/circuits/publication.py "$yosys" "$out"/[0-9]*/analysis
python3 tests/spec/decomposition/cohort_rtl.py "$cli" "$out" "$rtl" "$obj" --suite "$suite" --trace-failures
python3 tests/spec/cover/score.py "$out"
