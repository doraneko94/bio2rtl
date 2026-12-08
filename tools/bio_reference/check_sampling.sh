#!/usr/bin/env bash
# Run the four predefined unrestricted-input proofs and a one-cycle negative control.
set -eu
bridge=$(realpath "$1")
sw=$(realpath "$2")
out=${3:-build/bio-sampling}
mkdir -p "$out"
cargo build --release --locked --bin bio2rtl
baseline=docs/baseline/bio-gpio-sampling.json
run_case() {
    local name=$1 mask=$2 contract=$3 dest=$4 expected_rc=$5
    local tmp rc=0 program="$sw/$name/$name"
    mkdir -p "$dest"
    tmp=$(mktemp -d "$dest/report.XXXXXXXX")
    /usr/bin/time -o "$dest/resources.tsv" -f '%e\t%M\t%x' \
        timeout 1800 prlimit --as=8589934592 -- target/release/bio2rtl analyze-sampling \
        --bridge "$bridge" --dis "$program.dis" --firmware "$program.bin" --input-gpio 16 \
        --sync-bypass-mask "$mask" --baseline "$contract" --report "$tmp/result.json" >"$dest/log" 2>&1 || rc=$?
    if [[ $rc == 124 ]]; then
        printf '{"status":"TIMEOUT"}\n' >"$tmp/result.json"
    elif [[ ! -s "$tmp/result.json" ]]; then
        printf '{"status":"ERROR","exit_code":%d}\n' "$rc" >"$tmp/result.json"
    fi
    mv "$tmp/result.json" "$dest/result.json"
    rmdir "$tmp"
    [[ $rc == "$expected_rc" ]] || return 1
    if [[ $expected_rc == 0 ]]; then
        rg -q '"status": "PASS"' "$dest/result.json"
    else
        rg -q '"different_property": "next_read_by_previous_pc"' "$dest/result.json"
    fi
}
pids=()
for name in clock_divider_by4 set_after_3_rises; do
    for mask in 0 65536; do
        run_case "$name" "$mask" "$baseline" "$out/$name-$mask" 0 &
        pids+=("$!")
    done
done
# A reduction from 70 to 68 half-clocks is one full fclk cycle.
dest="$out/shortened-counter-interval"
mkdir -p "$dest"
sed 's/"max_finite_half_cycles": 70/"max_finite_half_cycles": 68/' "$baseline" >"$dest/incorrect.json"
run_case set_after_3_rises 65536 "$dest/incorrect.json" "$dest" 1 &
pids+=("$!")
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
exit "$failed"
