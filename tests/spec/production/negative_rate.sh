#!/usr/bin/env bash
# Keep the original firmware words and request a sample period shorter than this service can sustain.
set -euo pipefail
cli=$(realpath "$1")
meter=$(realpath "$2")
out=$(realpath -m "$3")
mkdir -p "$out"
cp "$meter/meter.dis" "$out/meter.dis"
sed -e 's/^bio_clock_hz = 1000000$/bio_clock_hz = 5000000/' \
    -e 's/^quantum_divider_raw = 16777216$/quantum_divider_raw = 65536/' "$meter/bio2rtl.toml" >"$out/bio2rtl.toml"
"$cli" spec "$out/meter.dis" --pico-service -o "$out/analysis"
python3 - "$out" <<'PY'
import json
import sys
from pathlib import Path
out = Path(sys.argv[1])
r = json.loads((out/"analysis/report.json").read_text())
assert r["clock"]["bio_clock_hz"] == 5_000_000 and r["clock"]["quantum_divider_raw"] == 65_536
choices = r["allocation"]["prototype_choices"]
row = next(c for c in choices if c["method"] == "Exclusive CPU with SRAM service and SysTick" and c["devices"] == {"RP2040":1})
assert all(c["configured_period_meets_conditional_budget"] is False or c["selection_basis"].startswith("Hold closure") for c in choices[choices.index(row):]) and row["configured_period_counts"] == 24
assert row["configured_period_meets_conditional_budget"] is False
assert row["selection_basis"] == "Configured sample rate exceeds modeled capacity"
assert r["allocation"]["frequency_selection"]["configured_source"]["eligible"] == []
(out/"result.json").write_text(json.dumps(dict(scope="Counterfactual host configuration", machine_sha256=r["machine_sha256"], row=row),indent=2)+"\n")
PY
