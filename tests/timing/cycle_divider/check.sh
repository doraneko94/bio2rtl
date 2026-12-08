#!/usr/bin/env bash
set -eu
compiler=$(realpath "$1")
sw=$(realpath "$2")
dest=$(realpath -m "$3")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$dest"
program="$sw/clock_divider_by4/clock_divider_by4"
/usr/bin/time -o "$dest/divider.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
    "$compiler" build "$program.dis" -c "$fixture/bio2rtl.toml" --work-dir "$dest/work-divider" --build-dir "$dest/divider"
cmp "$program.bin" "$dest/divider/bio_program.bin"
boot=$(sed -n 's/^  "cold_boot_half_clocks": \([0-9]*\),/\1/p' "$dest/divider/clocked_pad_proof.json")
[[ $boot =~ ^[0-9]+$ ]]
timeout 60 "$BIO2RTL_STATE_BRIDGE" "$program.bin" 0 0 cycle-replay "$dest/divider/cycle_verification/half_clock.txt" 16 18 "$boot" >"$dest/divider-direct.log"
rg -qx "DIRECT PASS 12 $((12*(boot+4096)))" "$dest/divider-direct.log"
awk -v boot="$boot" '
{ pad[NR-1]=$1; for(i=0;i<4;i++) dest[NR-1,i]=$(i+2) }
function hold(x,n,  j) { for(j=0;j<n;j++) state=dest[state,x] }
END {
    state=0; hold(0,boot+512)
    if(pad[state]!=2) exit 1
    for(j=0;j<8;j++){
        hold(1,256); expected=(j%4==0 || j%4==3) ? 3 : 2
        if(pad[state]!=expected) exit 1
        hold(0,256); if(pad[state]!=expected) exit 1
        print "rising input", j+1, "driven value", expected-2
    }
    hold(2,16); if(pad[state]!=0) exit 1
}' "$dest/divider/cycle_verification/half_clock.txt" >"$dest/divider-pulses.log"
