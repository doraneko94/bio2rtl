#!/usr/bin/env bash
# Prove the HAL's full-bank compressed self jump from a completed host read.
set -euo pipefail
compiler=$(realpath "$1")
checker=$(realpath "$2")
rtl=$(realpath "$3")
projection=$(realpath "$4")
out=$(realpath -m "$5")
yosys=$(realpath "$(command -v "$6")")
z3=$(realpath "$(command -v "$7")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out/inputs/idle"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
# Cross-check the linked word against BioSharedState::init at the pinned HAL revision.
printf '%s\n' '.option rvc' '.text' '.global _start' '_start: c.j _start' >idle.S
riscv64-linux-gnu-as -march=rv32ic -mabi=ilp32 idle.S -o idle.o
riscv64-linux-gnu-ld -melf32lriscv -Ttext=0 -e _start idle.o -o idle.elf
riscv64-linux-gnu-objcopy -O binary -j .text idle.elf inputs/idle/program.bin
riscv64-linux-gnu-objdump -d -M numeric idle.elf >inputs/idle/program.dis
[[ $(od --endian=little -An -tx2 -v inputs/idle/program.bin | tr -d ' ') == a001 ]]
bash "$fixture/check.sh" "$rtl" ram "$yosys" "$z3"
cat ram/macro.smt2 "$fixture/uniform.smt2" >uniform.smt2
/usr/bin/time -f '%e %M %x' -o ram.tsv timeout 120 "$z3" uniform.smt2 >answers
diff -u <(printf '%s\n' sat unsat unsat) answers
bash "$fixture/../retirement/control.sh" "$compiler" "$projection" inputs cpu "$yosys" "$checker" registered-bus-uniform-readback idle 5
# Reject use of the uniform model if even one word differs outside the program.
cp cpu/idle/imem.bin different.bin
printf '\000\000\000\000' | dd of=different.bin bs=4 seek=1023 count=1 conv=notrunc status=none
if "$checker" prepare cpu/uncut.json wrong-split.json inputs/idle/program.bin inputs/idle/program.dis wrong.vh different.bin --uniform-readback >different.log 2>&1; then
    exit 1
fi
grep -Fq '1,024 identical complete words' different.log
echo '{"status":"PASS","program":"Xous HAL compressed self jump across one full bank","whole_host_initialization":"NOT_PROVED","scope":"Conditional from effective reset with an advancing core clock, a uniformly loaded bank and its confirmed RAM output. Initial registered response-valid and dead-cycle bits free. Within five advancing clocks every reachable microcycle can be stopped without a GPIO, FIFO, event or Quantum strobe. The single bank and loop do not establish shared GPIO initialization or safety of switching the RAM port from host to CPU."}' >result.json
