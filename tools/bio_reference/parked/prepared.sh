#!/usr/bin/env bash
# The separate prepared-host trial uses standard APB operations and never
# modifies the compiler's accepted input conditions or the original verdict.
set -euo pipefail
observer=$(realpath "$1")
images=$(realpath "$2")
checker=$(realpath "$3")
dir=$(realpath -m "$4")
compiler=$(realpath "$5")
reference=$(realpath "$6")
core_checker=$(realpath "$7")
yosys=$(realpath "$(command -v "$8")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$dir"
cd "$dir"
echo '{"status":"INCOMPLETE"}' >result.json
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$fixture/prepare.S" -o init.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start init.o -o init.elf
riscv64-linux-gnu-objcopy -O binary -j .text init.elf init.bin
riscv64-linux-gnu-objdump -d -M numeric init.elf >init.dis
mkdir -p images/park
cp init.bin images/park/program.bin
cp init.dis images/park/program.dis
bash "$fixture/../retirement/control.sh" "$compiler" "$reference" images core-proof "$yosys" "$core_checker" registered-bus park 256
if "$core_checker" core-proof/park/scalar.json core-proof/park/rules/retirement_words.json one-clock.json "$yosys" 1 >one-clock.log 2>&1; then
    echo 'An unreachable one-clock parking deadline was accepted' >&2
    exit 1
fi
grep -F 'a quiet loop within 1 advancing clocks was not established' one-clock.log >/dev/null
export PARK_OBSERVER="$observer" PARK_FIRMWARE="$PWD/init.bin"
cat >prepared-observer <<'END'
#!/usr/bin/env bash
set -eu
test "$3" = 1
exec "$PARK_OBSERVER" "$1" "$PARK_INITIAL" --prepare "$PARK_FIRMWARE" "$2"
END
chmod +x prepared-observer
for name in count32 count64 count4x8 shift32 crc32; do
    for initial in quiet pending; do
        output="$dir/$name/$initial"
        mkdir -p "$output"
        cp "$images/$name"/program.{bin,dis} "$output/"
        (cd "$output"
         export PARK_INITIAL="$initial"
         /usr/bin/time -o resources.tsv -f '%e %M %x' "$checker" "$name" "$dir/prepared-observer" >result.json
         awk '$1=="CLOCKS" {if ($2!=n || $3<1 || $4<256 || $5!=0 || NF!=5) exit 1; n++} END {if(n!=4) exit 1}' official.log
         grep -Fx 'PARK 0 0' official.log >/dev/null
         awk '$1=="PAD" || $1=="SAMPLES"' official.log >observed.pins)
    done
    cmp "$dir/$name/quiet/observed.pins" "$dir/$name/pending/observed.pins"
done
echo '{"status":"PASS","scope":"Finite independent official pin replay after separate four-core APB preparation; 308 transactions in each of two initializations per wide image with a loaded guard word. No arbitrary-state startup proof.","programs":5,"transactions_per_run":308,"initial_states":["quiet core1","core1 pending direction write"],"clocks_after_starting_prelude":256,"clocks_after_disabling_cores":64}' >result.json
