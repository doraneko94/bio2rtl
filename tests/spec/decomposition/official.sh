#!/usr/bin/env bash
# Reuse the baseline pin tester, clock, inputs and host operations with a passive PC probe.
set -euo pipefail
cli=$(realpath "$1"); out=$(realpath "$2"); rtl=$(realpath "$3"); obj=$(realpath "$4")
root=$(cd "$(dirname "$0")/../../.." && pwd)
src="$root/tests/spec/generality"
for opt in O1 O2; do
    folder="$out/optimizations/encoder-$opt"
    read_pc=$(python3 -c 'import json,sys; print(int(json.load(open(sys.argv[1]))["functions"]["evidence"]["read_pc"]))' "$folder/analysis/report.json")
    cc -O2 -fPIC -shared -DHOST -DCASE=3 "-DSAMPLE_PC=$read_pc" -include "$src/programs.c" -x c - -o "$folder/reference.so" <<'C'
const unsigned reference_mask = MASK;
const unsigned boot_probe_sample_pc = SAMPLE_PC;
C
    "$cli" prepare-imem "$folder/program.dis" --firmware "$folder/program.bin" --core 0 --layout full-bank --out "$folder/imem.bin"
    bash "$root/tests/timing/sampled_replay.sh" "$src/pads.cpp" "$rtl" "$obj" "$folder" "$folder/reference.so"
    python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); assert r["status"]=="NOT_REACHED_IN_TRACE" and r["quantum_releases"]==512 and r["actual_output_changes"]==0 and r["reference_output_changes_from_initialized_recurrence"]>0, r' "$folder/official.json"
done
# Successful initialized reconstructions are also tested from a real host start
# when comparing the three C development programs.
i=0
for name in fan alarm index; do
    i=$((i+1))
    folder="$out/previous-final/$name"
    cc -O2 -fPIC -shared -DHOST "-DHOLDOUT=$i" -include "$src/holdout.c" -x c - -o "$folder/reference.so" <<'C'
const unsigned reference_mask = PADS;
C
    "$cli" prepare-imem "$folder/program.dis" --firmware "$folder/program.bin" --core 0 --layout full-bank --out "$folder/imem.bin"
    bash "$root/tests/timing/sampled_replay.sh" "$src/pads.cpp" "$rtl" "$obj" "$folder" "$folder/reference.so"
done
