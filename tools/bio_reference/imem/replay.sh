#!/usr/bin/env bash
# Compare every byte through the unmodified upstream host readback interface.
set -euo pipefail
sim=$(realpath "$1")
image=$(realpath "$2")
core=$3
out=$(realpath -m "$4")
[[ $core =~ ^[0-3]$ ]]
size=$(stat -c %s "$image")
(( size > 0 && size <= 4096 && size % 4 == 0 ))
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
cp "$image" loaded.bin
{
    printf '{"fclk_mhz":1,"commands":[{"cmd":"load","core":%d,"bin":"loaded.bin"}' "$core"
    for ((i=0; i<size; i+=4)); do
        printf ',{"cmd":"peek","port":"imem%d","offset":%d}' "$core" "$i"
    done
    printf ']}\n'
} >commands.json
/usr/bin/time -f '%e %M %x' -o resources.tsv timeout 120 "$sim" commands.json >official.log
grep -E '^\[selftest\].*PASS$' official.log >/dev/null
od --endian=little -An -tx4 -w4 -v loaded.bin | awk '{printf "@0x%03x 0x%s\n",4*(NR-1),$1}' >expected
awk -v port="imem$core" '$1=="[peek]" {if($2!=port || NF!=5) exit 1; print $3,$5}' official.log >readback
diff -u expected readback
printf '{"status":"PASS","core":%d,"bytes_checked":%d,"scope":"one finite full-image APB readback in official bio-sim"}\n' "$core" "$size" >result.json
