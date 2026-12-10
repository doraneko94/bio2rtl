#!/usr/bin/env bash
# Assemble an additional executable. Only the verification side receives pins.v.
set -euo pipefail
cli=$(realpath "$1")
yosys=$(realpath "$2")
out=$(realpath -m "$3")
kind=$4
here=$(dirname "$(realpath "$0")")
src="$here/../$kind"
dst="$out/source"
mkdir -p "$dst"
case "$kind" in
    pulse_width) asm=meter.S; top=meter_pins; extra=(); macros=(); project=pulse_width ;;
    variable_pwm) asm=program.S; top=variable_pins; extra=(x5); macros=('FIELD_BITS 9' 'PWM_PIN 25'); project=variable_pwm ;;
    timeout) asm=program.S; top=timeout_pins; extra=(); macros=('FIELD_BITS 10'); project=request_timeout ;;
    *) exit 2 ;;
esac
# Move scratch register x6 to x11 and make an explicit ALU write to x20.
# Reorder two independent initializers. The program counter and branch targets
# change as well because boot now executes an additional copy.
sed -E 's/\bx6\b/x11/g;s/li x20, *0/add x20,x7,x0/; /_start:/a\    addi x12,x0,3
    1,/^sample:/ { /li x3, *0/ {h;d;}; /li x4, *0/ {p;g;}; }' "$src/$asm" >"$dst/program.S"
sed -e 's/bio_clock_hz = 1000000/bio_clock_hz = 2000000/' \
    -e 's/quantum_divider_raw = .*/quantum_divider_raw = 12648448/' \
    -e 's/"meter.dis"/"program.dis"/' "$src/bio2rtl.toml" >"$dst/bio2rtl.toml"
if [[ $kind == variable_pwm ]]; then
    sed -i -e 's/,511/,1023/g;s/,255/,511/g;s/srli x10,x7,8/srli x10,x7,9/g' \
        -e '/slli x11,x11,12/{N;s/12\n    slli x11,x11,12/12\n    slli x11,x11,13/;P;D;}' "$dst/program.S"
    sed -i -E '/name = "HIGH/s/gpio = ([0-9]+)/gpio = @\1/;s/gpio = 24/gpio = 25/; /name = "PWM"/i\    {name = "PERIOD8", gpio = 8}, {name = "HIGH9", gpio = 18},' "$dst/bio2rtl.toml"
    for ((pin=8;pin<=16;pin++)); do sed -i "s/gpio = @$pin}/gpio = $((pin+1))}/" "$dst/bio2rtl.toml"; done
elif [[ $kind == timeout ]]; then
    sed -i 's/,255/,1023/g' "$dst/program.S"
    sed -i '/name = "BUSY"/i\  {name = "LIMIT8", gpio = 16}, {name = "LIMIT9", gpio = 17},' "$dst/bio2rtl.toml"
fi
{
    printf '\x60define SAMPLE_PERIOD 193\n'
    for define in "${macros[@]}"; do printf '\x60define %s\n' "$define"; done
    cat "$src/pins.v"
} >"$dst/pins.v"
bash "$here/../sampled_build.sh" "$cli" "$yosys" "$out" "$dst" "$top" phase sync1 sync2 x3 x4 "${extra[@]}" pad_data
if [[ $# == 9 ]]; then
    printf '#define %s 1\n#include "%s/replay.cpp"\n' "${kind^^}" "$here" >"$dst/replay.cpp"
    bash "$here/../sampled_official.sh" "$cli" "$5" "$6" "$7" "$8" "$9" "$out" "$yosys" program "$project" 193 "$dst/replay.cpp"
elif [[ $# != 4 ]]; then
    exit 2
fi
