#!/usr/bin/env bash
# Run with BIO2RTL_STATE_BRIDGE and VERILATOR pointing to the pinned RTL tools.
set -eu
compiler=$(realpath "$1")
dest=$(realpath -m "$2")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$dest"
cd "$dest"
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$fixture/pwm.S" -o pwm.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start pwm.o -o pwm.elf
riscv64-linux-gnu-objdump -d -M numeric pwm.elf >pwm.dis
riscv64-linux-gnu-objcopy -O binary -j .text pwm.elf pwm.bin
/usr/bin/time -o resources.tsv -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- "$compiler" build pwm.dis -c "$fixture/bio2rtl.toml" --build-dir positive
cmp pwm.bin positive/bio_program.bin
# An explicitly requested event conversion must retain intentional wait semantics.
sed -e 's/timing-equivalent/event-equivalent/' -e 's/"time_ref"/"PWM"/' -e '/^\[timing\]/,$d' "$fixture/bio2rtl.toml" >quantum_as_events.toml
if "$compiler" build pwm.dis -c quantum_as_events.toml --build-dir unsafe_event >unsafe_event.log 2>&1; then exit 1; fi
rg 'quantum_wait needs timing analysis' unsafe_event.log
# A separate pin and reference divider exercise actual program specialization.
mkdir -p variant
(
    cd variant
    sed 's/lui x6, 0x40/lui x6, 0x80/' "$fixture/pwm.S" >pwm.S
    riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 pwm.S -o pwm.o
    riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start pwm.o -o pwm.elf
    riscv64-linux-gnu-objdump -d -M numeric pwm.elf >pwm.dis
    sed -e 's/gpio = 18/gpio = 19/' -e 's/4194304/8388608/' -e 's/= 256/= 512/g' -e 's/high_cycles = 64/high_cycles = 128/' "$fixture/bio2rtl.toml" >config.toml
    # Preserve this exact encoding: LUI 0x80 selects the phantom FIFO0 operand.
    # The specified empty FIFO prevents the source program from driving PWM.
    mkdir -p phantom
    cp pwm.S pwm.dis config.toml phantom/
    if "$compiler" build phantom/pwm.dis -c phantom/config.toml --work-dir phantom/work --build-dir phantom/result >phantom/log 2>&1; then exit 1; fi
    rg 'FAIL: no driven High' phantom/log
    # Same waveform, full GPIO width and external environment with a safe encoding.
    sed 's/lui x6, 0x40/lui x6, 0x40\n    slli x6, x6, 1/' "$fixture/pwm.S" >pwm.S
    riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 pwm.S -o pwm.o
    riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start pwm.o -o pwm.elf
    riscv64-linux-gnu-objdump -d -M numeric pwm.elf >pwm.dis
    /usr/bin/time -o resources.tsv -f '%e\t%M\t%x' timeout 1800 prlimit --as=8589934592 -- "$compiler" build pwm.dis -c config.toml --build-dir positive
)
sed 's/high_cycles = 64/high_cycles = 63/' "$fixture/bio2rtl.toml" >wrong_width.toml
if "$compiler" build pwm.dis -c wrong_width.toml --build-dir wrong_width >wrong_width.log 2>&1; then exit 1; fi
rg 'FAIL: PWM width' wrong_width.log
# Exercise the original proof bench on a broken copy of the actual RTL.
mkdir -p inverted
cp positive/clocked_verification/{timed_check.sv,reference.hex,tr1um.sv} inverted/
sed 's/\.Q(PWM), .QB(PWM_n)/.Q(PWM_n), .QB(PWM)/' positive/fixed_pwm.structural.v >inverted/mutant.v
if cmp -s positive/fixed_pwm.structural.v inverted/mutant.v; then exit 1; fi
cd inverted
"${VERILATOR:-verilator}" --binary --timing -j 4 --top-module timed_check -Wno-PINMISSING tr1um.sv mutant.v timed_check.sv >build.log 2>&1
ulimit -c 0
if obj_dir/Vtimed_check >mutation.log 2>&1; then exit 1; fi
rg 'FAIL cycle' mutation.log
