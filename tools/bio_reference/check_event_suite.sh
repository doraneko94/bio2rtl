#!/usr/bin/env bash
# Keep returning failure while a reset-to-steady observation differs.
set -eu
if [[ $# != 3 ]]; then
    echo 'usage: check_event_suite.sh BIO-STATE-BRIDGE bio-sim/sw GENERATED-CIRCUITS' >&2
    exit 2
fi
cargo build --locked --release --example prove-bio-events
failed=0
for contract in divider_event divider_fast pulse_counter_event short_pulses_sync1 short_pulses_sync2; do
    name=set_after_3_rises
    if [[ $contract == divider_event || $contract == divider_fast ]]; then name=clock_divider_by4; fi
    dest="build/bio-event-proof/$name/$contract"
    mkdir -p "$dest"
    report=$(mktemp -d "$dest/attempt.XXXXXX")
    rc=0
    /usr/bin/time -o "$dest/resources.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
        target/release/examples/prove-bio-events --bridge "$1" --dis "$2/$name/$name.dis" \
        --firmware "$2/$name/$name.bin" --build "$3/$name" --contract "tests/timing/$contract.json" \
        --scratch "$dest" --report "$report/result.json" || rc=$?
    if [[ $rc == 124 ]]; then
        printf '{"status":"TIMEOUT"}\n' >"$report/result.json"
    elif [[ ! -s "$report/result.json" || $rc -gt 1 ]]; then
        printf '{"status":"ERROR","exit_code":%d}\n' "$rc" >"$report/result.json"
    fi
    mv "$report/result.json" "$dest/result.json"
    if [[ -f "$report/result.md" ]]; then
        mv "$report/result.md" "$dest/result.md"
    else
        printf 'Verifier exit code %d. See result.json.\n' "$rc" >"$dest/result.md"
    fi
    rmdir "$report"
    if [[ $rc != 0 ]]; then failed=1; fi
done
exit "$failed"
