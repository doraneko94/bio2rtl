#!/usr/bin/env bash
# Usage: bash check_suite.sh BIO-PIN-TRACE [bio-sim/sw C-BUILD-ROOT]
# Run every case even after finding a counterexample. Keep its nonzero verdict.
set -eu
if [[ $# != 1 && $# != 3 ]]; then
    echo 'usage: check_suite.sh BIO-PIN-TRACE [bio-sim/sw C-BUILD-ROOT]' >&2
    exit 2
fi
oracle=$1
cargo build --locked --release --example check-bio-pins
failed=0
run_case() {
    local work=$1 stimulus=$2 frequency=$3 dis=$4 built=$5
    shift 5
    mkdir -p "$work"
    local rc=0
    /usr/bin/time -o "$work/resources.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
        target/release/examples/check-bio-pins "$oracle" "$dis" "$built" \
        "tests/bio_pins/$stimulus.json" "$work" --fclk-mhz "$frequency" "$@" > "$work/result.json" || rc=$?
    if [[ $rc != 0 ]]; then failed=1; fi
    if [[ $rc == 124 ]]; then
        echo '{"status":"TIMEOUT"}' > "$work/result.json"
    elif [[ ! -s "$work/result.json" ]]; then
        printf '{"status":"ERROR","process_exit":%d}\n' "$rc" > "$work/result.json"
        failed=1
    fi
    echo "$work/result.json (exit $rc)"
}
for listing in tests/fixtures/python-listings/*/*.dis; do
    project=$(basename "$(dirname "$listing")")
    stem=$(basename "$listing" .dis)
    stimulus=tick-1
    if [[ "$project" == i2c_gpio_2bit ]]; then stimulus=i2c-address; fi
    dest=build/bio-pin-regression
    run_case "$dest/frozen/$project/$stimulus" "$stimulus" 1 "$listing" "build/historical-regression/$project" --historical-listing
    if [[ $# == 3 ]]; then
        dis="$2/$stem/$stem.dis"
        bin="$2/$stem/$stem.bin"
        run_case "$dest/source/$project/$stimulus" "$stimulus" 1 "$dis" "$3/$project" "$bin"
        run_case "$dest/source/$project/$stimulus-100MHz" "$stimulus" 100 "$dis" "$3/$project" "$bin"
        if [[ $stimulus == tick-1 ]]; then
            run_case "$dest/source/$project/tick-128" tick-128 1 "$dis" "$3/$project" "$bin"
        fi
    fi
done
exit "$failed"
