#!/usr/bin/env bash
set -eu
compiler=$(realpath "$1")
dest=$(realpath -m "$2")
fixture=$(dirname "$(realpath "$0")")
for variant in three four sixteen; do
    mkdir -p "$dest/$variant-source"
    (
        cd "$dest/$variant-source"
        source="$fixture/filter.S"
        if [[ $variant == three ]]; then
            qdiv=8388608 input=16 output=18 samples=3
            args=(--defsym samples=3 --defsym input_shift=0)
            cp "$fixture/bio2rtl.toml" config.toml
        elif [[ $variant == four ]]; then
            qdiv=6291456 input=17 output=19 samples=4
            args=(--defsym samples=4 --defsym input_shift=1)
            sed -e 's/gpio = 16/gpio = 17/' -e 's/gpio = 18/gpio = 19/' -e 's/8388608/6291456/' \
                -e 's/consecutive_samples = 3/consecutive_samples = 4/' -e 's/= 256/= 192/' "$fixture/bio2rtl.toml" >config.toml
        else
            source="$fixture/counted.S"
            qdiv=8388608 input=16 output=18 samples=16
            args=()
            sed 's/consecutive_samples = 3/consecutive_samples = 16/' "$fixture/bio2rtl.toml" >config.toml
        fi
        riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "${args[@]}" "$source" -o filter.o
        riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start filter.o -o filter.elf
        riscv64-linux-gnu-objdump -d -M numeric filter.elf >filter.dis
        riscv64-linux-gnu-objcopy -O binary -j .text filter.elf filter.bin
        /usr/bin/time -o "$dest/$variant.tsv" -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- \
            "$compiler" build filter.dis -c config.toml --work-dir "$dest/$variant-work" --build-dir "$dest/$variant"
        cmp filter.bin "$dest/$variant/bio_program.bin"
        timeout 60 "$BIO2RTL_STATE_BRIDGE" filter.bin 0 0 "$qdiv" sample-replay \
            "$dest/$variant/cycle_verification/half_clock.txt" "$input" "$output" >"$dest/$variant-direct.log"
        awk -v n="$samples" -v q="$((qdiv >> 16))" -f "$fixture/pulses.awk" \
            "$dest/$variant/cycle_verification/half_clock.txt" >"$dest/$variant-pulses.log"
        rg -qx 'DIRECT PASS 12 196608' "$dest/$variant-direct.log"
    )
done
cd "$dest/three-source"
sed 's/mode = "timing-equivalent"/mode = "cycle-equivalent"/' config.toml >cycle.toml
if "$compiler" build filter.dis -c cycle.toml --work-dir "$dest/mode-work" --build-dir "$dest/mode" >"$dest/mode.log" 2>&1; then exit 1; fi
rg -q 'UNSUPPORTED: incompatible GPIO mode' "$dest/mode.log"
sed 's/consecutive_samples = 3/consecutive_samples = 2/' config.toml >wrong.toml
if timeout 1800 prlimit --as=8589934592 -- "$compiler" build filter.dis -c wrong.toml --work-dir "$dest/wrong-work" --build-dir "$dest/wrong" >"$dest/wrong.log" 2>&1; then exit 1; fi
rg 'FAIL: sample filter contract at half-clock' "$dest/wrong.log"
bash "$fixture/mutations.sh" "$dest"
