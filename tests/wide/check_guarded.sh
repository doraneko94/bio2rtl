#!/usr/bin/env bash
# Additional images only. Compare the complete mapped circuits byte for byte
# with the independently checked original builds. Verify both official replays.
set -euo pipefail
compiler=$(realpath "$1")
pins=$(realpath "$2")
firmware=$(realpath "$3")
observer=$(realpath "$4")
images=$(realpath "$5")
original=$(realpath "$6")
out=$(realpath -m "$7")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
for name in count32 count64 count4x8 shift32 crc32; do
    d="$out/$name"
    mkdir -p "$d"
    ( cd "$images/$name"
      /usr/bin/time -o official.tsv -f '%e %M %x' "$firmware" "$name" "$observer" >official.json
      "$observer" program.bin stimulus.hex 1 --initial-next-word 01450ab3 >outside.log
      awk '$1=="PAD" || $1=="SAMPLES"' official.log >default.pins
      awk '$1=="PAD" || $1=="SAMPLES"' outside.log | cmp default.pins -
    )
    /usr/bin/time -o "$d/build.tsv" -f '%e %M %x' "$compiler" build "$images/$name/program.dis" -c "$fixture/bio2rtl.toml" --work-dir "$d/work" --build-dir "$d/published" >"$d/build.log" 2>&1
    cmp "$original/$name/published/wide_gpio.structural.v" "$d/published/wide_gpio.structural.v"
    /usr/bin/time -o "$d/contract.tsv" -f '%e %M %x' "$pins" "$d/published" "$name" --yosys "$BIO2RTL_PROOF_YOSYS" "$d/pin-contract"
done
