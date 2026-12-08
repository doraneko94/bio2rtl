#!/usr/bin/env bash
# The original startup failure is expected. A missing bound, wrong baseline,
# failed direct replay or tool error has a different exit code.
set -eu
bridge=$(realpath "$1")
sw=$(realpath "$2")
build=$(realpath "$3")
dest=${4:-build/bio-event-dwell}
baseline=${5:-docs/baseline/bio-event-dwell.json}
cargo build --release --locked --example prove-bio-events
for name in clock_divider_by4 set_after_3_rises; do
    contract=divider_event
    if [[ $name == set_after_3_rises ]]; then contract=pulse_counter_event; fi
    mkdir -p "$dest/$name"
    attempt=$(mktemp -d "$dest/$name/run.XXXXXXXX")
    rc=0
    /usr/bin/time -o "$attempt/resources.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
        target/release/examples/prove-bio-events --bridge "$bridge" --dis "$sw/$name/$name.dis" \
        --firmware "$sw/$name/$name.bin" --build "$build/$name" --scratch "$attempt" \
        --report "$attempt/result.json" --contract "tests/timing/$contract.json" --derive-common-dwell \
        --dwell-baseline "$baseline" >"$attempt/proof.log" 2>&1 || rc=$?
    if [[ $rc != 1 || ! -s "$attempt/result.json" ]]; then
        echo "dwell regression failed ($rc); see $attempt/proof.log" >&2
        exit 1
    fi
    echo "$name dwell regression passed; report $attempt/result.json"
done
