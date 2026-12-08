#!/usr/bin/env bash
# Reach a genuine x31 operand read on the same official cycle bridge.
set -eu
bridge=$(realpath "$1")
dest=$(realpath -m "$2")
mkdir -p "$dest"
cd "$dest"
cat >read_count.S <<'ASM'
.text
.globl _start
_start:
    addi x5, x31, 0
    j _start
ASM
riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 read_count.S -o read_count.o
riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start read_count.o -o read_count.elf
riscv64-linux-gnu-objcopy -O binary -j .text read_count.elf read_count.bin
ulimit -c 0
coproc ORACLE { exec timeout 60 "$bridge" read_count.bin 0 0 cycle 2>reference.log; }
pid=$ORACLE_PID
exec {read_fd}<&"${ORACLE[0]}"
exec {write_fd}>&"${ORACLE[1]}"
steps=0
while read -r tag id _ <&"$read_fd"; do
    if [[ $tag == STATE ]]; then
        printf '%s 0 0\n' "$id" >&"$write_fd"
        steps=$((steps+1))
    fi
done
exec {write_fd}>&- {read_fd}<&-
rc=0
wait "$pid" || rc=$?
[[ $steps -gt 0 && $rc == 1 ]]
rg -q 'UNSUPPORTED: core 0 clock counter selected' reference.log
