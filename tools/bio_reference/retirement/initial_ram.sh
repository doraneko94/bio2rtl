#!/usr/bin/env bash
# Same binary and host reset/load/start, including the same idle intervals.
# Select only the initial value of an unprogrammed word in the official RAM.
set -euo pipefail
observer=$(realpath "$1")
inputs=$(realpath "$2")
out=$(realpath -m "$3")
mapped=$(realpath "$4")
yosys=$(realpath "$(command -v "$5")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
summary=$(mktemp ./events.XXXXXX)
trap 'test ! -e "$summary" || unlink "$summary"' EXIT
for name in count32 count64 count4x8 shift32 crc32; do
    mkdir -p "$name"
    d="$inputs/$name"
    for initial in 00000000 01450ab3; do
        if [[ "$name" == count32 ]]; then export BIO2RTL_OPERAND_TRACE="$PWD/$name/$initial.reads"; fi
        "$observer" "$d/program.bin" "$d/stimulus.hex" 1 --initial-next-word "$initial" >"$name/$initial.log"
        unset BIO2RTL_OPERAND_TRACE
        grep -Fx 'SAMPLES 160416' "$name/$initial.log" >/dev/null
        awk '$1=="PAD" {print $2,$3,$4}' "$name/$initial.log" >"$name/$initial.pins"
    done
    awk '$1=="PAD" {print $2,$3,$4}' "$d/official.log" >"$name/original.pins"
    cmp "$name/original.pins" "$name/00000000.pins"
    # Check the first request was accepted and released. The fifth event in
    # the adversarial run is an unsolicited ACK during the host's low period.
    head -n 4 "$name/00000000.pins" >"$name/accepted.pins"
    head -n 4 "$name/01450ab3.pins" | cmp "$name/accepted.pins" -
    awk 'NR==3 && ($2!="01ff0000" || substr($3,1,2)!="01") {exit 1}
         NR==4 && ($2!="01ff0000" || substr($3,1,2)!="00") {exit 1}
         END {if (NR!=4) exit 1}' "$name/accepted.pins"
    cycle=$(awk 'NR==5 && $2=="01ff0000" && $3=="01ff0000" {print $1}' "$name/01450ab3.pins")
    next_normal=$(awk 'NR==5 {print $1}' "$name/00000000.pins")
    test -n "$cycle" && test "$cycle" -lt "$next_normal"
    # Hex input line 1 is the pre-reset level; line 2 is sampled cycle 1.
    awk -v end="$cycle" 'NR>522 && NR<=end+1 && $1!="1e" {exit 1}
        NR==522 && $1!="1e" {exit 1} END {if (end<522 || NR<=end+1) exit 1}' "$d/stimulus.hex"
    # Use the final published scalar circuit. Prove the differing bit for
    # every stored word and other pin value while RESET and REQ are low.
    cp "$mapped/$name/published/gpio_transfers/handshake/cells.v" "$name/cells.v"
    cp "$mapped/$name/published/wide_gpio.structural.v" "$name/published.v"
    (cd "$name"
     /usr/bin/time -o pin-sat.tsv -f '%e %M %x' "$yosys" -Q -p 'read_verilog cells.v published.v; hierarchy -check -top wide_gpio; proc; flatten; async2sync; opt; check -assert; sat -seq 1 -set RESET 0 -set REQ 0 -prove ACK_O 0 -prove ACK_OE 1 -verify' >pin-sat.log)
    printf '%s %s %s\n' "$name" "$cycle" "$next_normal" >>"$summary"
done
grep -Fx '546 36 7 21 0' count32/00000000.reads
grep -Fx '545 36 21 10 20' count32/01450ab3.reads
mv "$summary" events.tsv
echo '{"status":"FAIL","scope":"All five original firmwares with arbitrary initial unloaded instruction RAM","mutation_of_reachable_code":false,"host_input":"identical","initial_next_word":"01450ab3","observed":"unsolicited second ACK while REQ remains low","default_trace_reproduced":true,"published_tr1um_ack_while_req_low":"SAT: driven low for every state"}' >result.json
