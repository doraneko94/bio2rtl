#!/usr/bin/env bash
# Compare equally long local RAM images. The reachable original instructions and
# external stimulus are identical. Only a word following the last branch changes.
set -euo pipefail
observer=$(realpath "$1")
case_dir=$(realpath "$2")
dir=$(realpath -m "$3")
mkdir -p "$dir"
cd "$dir"
echo '{"status":"INCOMPLETE"}' >result.json
for tag in zero rs1 rs2 both; do
    cp "$case_dir/program.bin" "$tag.bin"
    case "$tag" in
        zero) printf '\x00\x00\x00\x00' ;;
        rs1)  printf '\x13\x00\x0a\x00' ;;
        rs2)  printf '\x13\x00\x40\x01' ;;
        both) printf '\x13\x00\x4a\x01' ;;
    esac >>"$tag.bin"
    "$observer" "$tag.bin" "$case_dir/stimulus.hex" 1 >"$tag.log"
    awk '$1=="PAD" {print $3,$4}' "$tag.log" >"$tag.events"
    awk '$1=="PAD" {print $2,$3,$4}' "$tag.log" >"$tag.timed"
    grep -Fx 'SAMPLES 160416' "$tag.log" >/dev/null
done
for tag in rs1 rs2 both; do
    cmp zero.events "$tag.events"
    cmp rs1.timed "$tag.timed"
    if cmp -s zero.timed "$tag.timed"; then exit 1; fi
done
awk 'NR==5 {print; if ($1!=887) exit 1}' zero.timed
awk 'NR==5 {print; if ($1!=885) exit 1}' rs1.timed
echo '{"scope":"finite official simulation","transactions":308,"sampled_cycles":160416,"pin_event_values_and_order":"PASS","cycle_timestamps_equal":"FAIL","first_difference_cycles":[887,885]}' >result.json
