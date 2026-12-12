#!/usr/bin/env bash
# Use the deploy pin allocator, then insert the strict deployed core into its board shell.
set -euo pipefail
dir=$(realpath "$1")
out=$(realpath "$2")
style=$3
sed -e 's/timing-equivalent/sample-equivalent/' -e '/sampled_divider_restart/d' "$out/project.toml" > "$out/board-project.toml"
"$BIO2RTL" deploy "$dir/$style.dis" -c "$out/board-project.toml" --board ulx3s-85 -o "$out/pin-project"
python3 tests/timing/shared_time/board.py "$out/deployment/core.sv" "$out/pin-project/ulx3s-85" "$out/fpga"
(cd "$out/fpga" && "${ECPPACK:-ecppack}" --compress top.config compressed.bit)
