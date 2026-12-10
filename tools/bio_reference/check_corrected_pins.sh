#!/usr/bin/env bash
# Repeat the original startup stimuli against current shipped executable bytes.
set -euo pipefail
oracle=$(realpath "$1")
sw=$(realpath "$2")
build=$(realpath "$3")
dest=$(realpath -m "$4")
checker=$(realpath target/release/examples/check-bio-pins)
for dis in examples/*/*.dis; do
    project=$(basename "$(dirname "$dis")")
    stem=$(basename "$dis" .dis)
    image="$sw/$stem/$stem.bin"
    tests=(tick-1:1 tick-1:100 tick-128:1)
    if [[ $project == i2c_gpio_2bit ]]; then tests=(i2c-address:1 i2c-address:100); fi
    for test in "${tests[@]}"; do
        stimulus=${test%:*}
        mhz=${test#*:}
        dir="$dest/$project/$stimulus-${mhz}MHz"
        mkdir -p "$dir"
        code=0
        /usr/bin/time -o "$dir/resources.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
            "$checker" "$oracle" "$dis" "$build/$project" "tests/bio_pins/$stimulus.json" "$dir" --fclk-mhz "$mhz" "$image" >"$dir/result.json" || code=$?
        # A mismatch must retain its actual FAIL verdict and concrete trace.
        case "$code" in
            0) rg -q '"status": "PASS"' "$dir/result.json" ;;
            1) rg -q '"status": "FAIL"' "$dir/result.json" ;;
            *) exit "$code" ;;
        esac
        test -s "$dir/pins.csv"
    done
done
