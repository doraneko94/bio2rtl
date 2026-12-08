#!/usr/bin/env bash
# Elaborate the unchanged pinned design and three independent wiring faults.
set -euo pipefail
upstream=$(realpath "$1")
dest=$(realpath -m "$2")
repo=$(cd "$(dirname "$0")/../../.." && pwd)
vtool=${VERILATOR:-verilator}
test "$(git -C "$upstream" rev-parse HEAD)" = 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git -C "$upstream" diff --quiet HEAD -- rtl rtl.f
mkdir -p "$dest"
cargo build --locked --manifest-path "$repo/Cargo.toml" --example check-raw-gpio-projection
checker="$repo/target/debug/examples/check-raw-gpio-projection"
cd "$upstream"
"$vtool" --version >"$dest/verilator.txt"
for case_id in official combinational second_register falling_edge; do
    dir="$dest/$case_id"
    mkdir -p "$dir"
    echo '{"status":"INCOMPLETE"}' >"$dir/result.json"
    filelist=rtl.f
    if [[ $case_id != official ]]; then
        case "$case_id" in
            combinational) old='= gpio_out[gp] ^ out_invert[gp];' new='= gpio_out[gp] ^ out_invert[gp] ^ bio_gpio[gp].pi;' ;;
            second_register) old='gpio_in_sync1 <= gpio_in_sync0;' new='gpio_in_sync1 <= gpio_in;' ;;
            falling_edge) old=$'always @(posedge aclk) begin\n        gpio_in_sync0 <= gpio_in;' new=$'always @(negedge aclk) begin\n        gpio_in_sync0 <= gpio_in;' ;;
        esac
        # Match exactly once, across the line break for the clock-edge mutant.
        OLD="$old" NEW="$new" perl -0777 -pe '($n = s/\Q$ENV{OLD}\E/$ENV{NEW}/g) == 1 or die "mutation match count $n";' rtl/bio_bdma.sv >"$dir/bio_bdma.sv"
        awk -v f="$dir/bio_bdma.sv" '$0=="rtl/bio_bdma.sv" {print f; n++; next} {print} END {if(n!=1) exit 1}' rtl.f >"$dir/inputs.f"
        filelist="$dir/inputs.f"
    fi
    /usr/bin/time -o "$dir/elaboration.tsv" -f '%e\t%M\t%x' \
        timeout 120 "$vtool" --xml-only --flatten -O0 --Mdir "$dir" --top-module bio_bdma_wrapper \
        +define+SIM +define+USE_OSS_BRIDGE -Wno-fatal -Wno-BLKANDNBLK -Wno-WIDTH -Wno-COMBDLY \
        -Wno-CASEINCOMPLETE --no-timing -Wno-UNOPTFLAT -Wno-TIMESCALEMOD -Wno-STMTDLY \
        -f "$filelist" >"$dir/elaboration.log" 2>&1
    status=0
    /usr/bin/time -o "$dir/check.tsv" -f '%e\t%M\t%x' timeout 60 "$checker" \
        "$dir/Vbio_bdma_wrapper.xml" "$dir/result.json" >"$dir/check.log" 2>&1 || status=$?
    if [[ $case_id == official ]]; then
        [[ $status == 0 ]]
    else
        [[ $status == 1 ]]
        rg -q 'raw GPIO has an unexpected consumer|extra combinational raw GPIO consumer' "$dir/check.log"
    fi
done
