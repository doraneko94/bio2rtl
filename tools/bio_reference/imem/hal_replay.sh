#!/usr/bin/env bash
# Replay the first all-core phase of BioSharedState::init on an exclusively owned simulator.
set -euo pipefail
sim=$(realpath "$1")
image=$(realpath "$2")
out=$(realpath -m "$3")
fst2vcd=$(realpath "$(command -v "${4:-fst2vcd}")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
[[ $(stat -c %s "$image") == 4096 ]]
od --endian=little -An -tx4 -w4 -v "$image" | awk '$1!="a001a001" {exit 1}'
cp "$image" idle.bin
{
    echo '{"fclk_mhz":1,"trace":{"file":"./startup.fst"},"commands":[{"cmd":"poke","name":"sfr_config","value":768}'
    echo ',{"cmd":"poke","name":"sfr_extclock","value":0}'
    for core in 0 1 2 3; do printf ',{"cmd":"poke","name":"sfr_qdiv%d","value":0}\n' "$core"; done
    echo ',{"cmd":"start","cores":[]}'
    for core in 0 1 2 3; do printf ',{"cmd":"load","core":%d,"bin":"idle.bin"}\n' "$core"; done
    for core in 0 1 2 3; do
        for ((a=0;a<4096;a+=4)); do printf ',{"cmd":"peek","port":"imem%d","offset":%d}\n' "$core" "$a"; done
    done
    echo ',{"cmd":"start","cores":[0,1,2,3]}'
    for ((i=0;i<16;i++)); do
        for core in 0 1 2 3; do printf ',{"cmd":"peek","offset":%d}\n' "$((32+4*core))"; done
    done
    echo ',{"cmd":"poke","name":"sfr_fifo_clr","value":15},{"cmd":"start","cores":[]}'
    echo ',{"cmd":"peek","offset":12},{"cmd":"peek","offset":0}]}'
} >commands.json
/usr/bin/time -f '%e %M %x' -o resources.tsv timeout 180 "$sim" commands.json >official.log
grep -Eq '^\[selftest\].*PASS$' official.log
awk 'BEGIN {for(b=0;b<4;b++) for(i=0;i<1024;i++) printf "imem%d @0x%03x 0xa001a001\n",b,4*i}' >expected
awk '$1=="[peek]" && $2 ~ /^imem/ {print $2,$3,$5}' official.log >readback
diff -u expected readback
awk 'BEGIN {for(i=0;i<16;i++) for(b=0;b<4;b++) printf "@0x%03x\n",32+4*b}' >fifo-order
awk '$1=="[peek]" && $2=="sfr" && $3 ~ /^@0x02[048c]$/ {print $3}' official.log >observed-order
diff -u fifo-order observed-order
awk '$1=="[peek]" && $2=="sfr" && ($3=="@0x00c" || $3=="@0x000") {print $3,$5}' official.log >final-registers
diff -u <(printf '%s\n' '@0x00c 0x00000000' '@0x000 0x00000000') final-registers
test -s startup.fst
"$fst2vcd" -f startup.fst | awk -f "$fixture/idle_pins.awk" >pins.json
echo '{"status":"PASS","scope":"Finite official simulation of the first exclusive HAL phase. Default simulator power-up, clocking mode 3, four full banks written then read, all cores restarted, 64 host RX reads, FIFO clear, all stopped. Final FIFO levels and run-state zero. GPIO value and output enable zero throughout the captured waveform. Excludes per-core mem_init_code, other initial states and the physical board."}' >result.json
