#!/usr/bin/env bash
# Reuse the normal sample board pin allocator, then place the strict clocked RTL.
set -euo pipefail
listing=$(realpath "$1")
strict=$(realpath "$2")
work=$(realpath -m "$3")
mkdir -p "$work"
sed -e 's/mode="timing-equivalent"/mode="sample-equivalent"/' -e '/sampled_divider_restart/d' "$strict/project.toml" >"$work/sample.toml"
"$BIO2RTL" deploy "$listing" -c "$work/sample.toml" --board ulx3s-85 -o "$work/ports"
python3 tests/timing/shared_time/board.py "$strict/deployment/core.sv" "$work/ports/ulx3s-85" "$work/strict"
