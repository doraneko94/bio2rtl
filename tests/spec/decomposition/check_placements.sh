#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd)
out=$(realpath "$1")
pioasm=$(realpath "$2")
yosys=$(realpath "$3")
cd "$out/variants"
for file in "$out/previous-final/index/analysis/"*.pio; do "$pioasm" -o json "$file" "$file.json"; done
python3 - "$root/tests/spec/platform.py" "$out/previous-final/index/analysis" <<'PY'
import runpy, sys
runpy.run_path(sys.argv[1])['verify_terminal'](sys.argv[2],7)
PY
for kind in bom packages; do
    python3 "$root/tests/spec/prove_$kind.py" parallel/report.json "$out/$kind" "$yosys"
done
python3 "$root/tests/spec/prove_cascade.py" "$out/variants" "$out/cascade" "$yosys"
