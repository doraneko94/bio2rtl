#!/usr/bin/env bash
# Reuse the independently built C firmware, including its compressed instructions.
set -eu
compiler=$(realpath "$1")
sw=$(realpath "$2")
dest=$(realpath -m "$3")
fixture=$(dirname "$(realpath "$0")")
program="$sw/set_after_3_rises/set_after_3_rises"
mkdir -p "$dest"
sed 's/gpio_sync_bypass_mask = 0/gpio_sync_bypass_mask = 65536/' "$fixture/bio2rtl.toml" >"$dest/sync1.toml"
build_case() {
    local name=$1 config=$2 mask=$3
    /usr/bin/time -o "$dest/$name.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
        "$compiler" build "$program.dis" -c "$config" --work-dir "$dest/work-$name" --build-dir "$dest/$name" || return 1
    cmp "$program.bin" "$dest/$name/bio_program.bin" || return 1
    local boot
    boot=$(sed -n 's/^  "cold_boot_half_clocks": \([0-9]*\),/\1/p' "$dest/$name/clocked_pad_proof.json")
    [[ $boot =~ ^[0-9]+$ ]] || return 1
    timeout 60 "$BIO2RTL_STATE_BRIDGE" "$program.bin" 0 "$mask" cycle-replay "$dest/$name/cycle_verification/half_clock.txt" 16 18 "$boot" >"$dest/$name-direct.log" || return 1
    rg -qx "DIRECT PASS 12 $((12*(boot+4096)))" "$dest/$name-direct.log" || return 1
    awk -v boot="$boot" -f "$fixture/pulses.awk" "$dest/$name/cycle_verification/half_clock.txt" >"$dest/$name-pulses.log"
}
build_case sync1 "$dest/sync1.toml" 65536 &
pid=$!
failed=0
build_case sync2 "$fixture/bio2rtl.toml" 0 || failed=1
wait "$pid" || failed=1
[[ $failed == 0 ]]
bash "$fixture/mutations.sh" "$dest"
