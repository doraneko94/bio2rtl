#!/usr/bin/env bash
# Positive Dabao bring-up probe: exactly one FIFO0 publication after a clean start.
set -euo pipefail
compiler=$(realpath "$1")
sim=$(realpath "$2")
out=$(realpath -m "$3")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$fixture/../../../tests/wide/startup_marker.S" -o marker.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start marker.o -o marker.elf
riscv64-linux-gnu-objcopy -O binary -j .text marker.elf marker.bin
riscv64-linux-gnu-objdump -d -M numeric marker.elf >marker.dis
"$compiler" prepare-imem marker.dis --firmware marker.bin --core 0 --layout dabao-console --out console.bin >load.json
bash "$fixture/replay.sh" "$sim" console.bin 0 readback
cat >commands.json <<'JSON'
{"fclk_mhz":1,"trace":{"file":"./marker.fst"},"commands":[
 {"cmd":"load","core":0,"bin":"console.bin"},
 {"cmd":"start","cores":[0]},
 {"cmd":"run","cycles":256},
 {"cmd":"peek","name":"sfr_flevel"},
 {"cmd":"fifo_read","bank":0,"count":1},
 {"cmd":"run","cycles":256},
 {"cmd":"peek","name":"sfr_flevel"}
]}
JSON
/usr/bin/time -f '%e %M %x' -o resources.tsv timeout 120 "$sim" commands.json >official.log
grep -E '^\[selftest\].*PASS$' official.log >/dev/null
awk '$1=="[peek]" {print $NF}' official.log >levels
diff -u <(printf '%s\n' 0x00000001 0x00000000) levels
grep -F '[0] = 0x0000025a' official.log >/dev/null
test -s marker.fst
echo '{"status":"PASS","scope":"Finite official pin-level chip simulation of a normal core0 startup with an allocated empty FIFO0. One marker read, queue empty 256 clocks later.","device":"not measured"}' >result.json
