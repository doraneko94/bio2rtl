#!/usr/bin/env bash
# Compare a compressed shift by 19 and a harmless upper immediate with
# otherwise identical writes that select the BIO x20 read address. On the
# 1 MHz reference both inputs and the host are idle. Quantum is 128 clocks,
# outputs snap on core 0. Examine the complete first 4096 half-clocks.
set -euo pipefail
compiler=$(realpath "$1")
bridge=$(realpath "$2")
root=$(realpath -m "$3")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$root"
for variant in 0 1 2 3 4 5; do
    dir="$root/$variant"
    mkdir -p "$dir"
    cd "$dir"
    riscv64-linux-gnu-as -march=rv32ic -mabi=ilp32 --defsym variant="$variant" "$fixture/firmware.S" -o program.o
    riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start program.o -o program.elf
    riscv64-linux-gnu-objdump -d -M numeric program.elf >program.dis
    riscv64-linux-gnu-objcopy -O binary -j .text program.elf program.bin
    args=(analyze-updates program.dis --entry probe_start --exit publish --live 8 --output region)
    if [[ $variant == 0 || $variant == 4 ]]; then
        "$compiler" "${args[@]}" >compiler.log
        safe=1
    else
        if "$compiler" "${args[@]}" >compiler.log 2>&1; then exit 1; fi
        rg -q 'UNSUPPORTED: phantom_quantum_wait' compiler.log
        safe=0
    fi
    echo '0 4096' | timeout 60 "$bridge" program.bin event-witness 0 8388608 >official.log
    awk -v safe="$safe" '
      /^WITNESS / {
          t++
          if ($2 != 0 && $2 != 262144) exit 1
          if (drive && $2 == 0) exit 1
          if ($2 && !drive) drive=t
          if ($2 && $3 != 0 && $3 != 262144) exit 1
          if (rise && $3 != 262144) exit 1
          if ($2 && $3 && !rise) rise=t
      }
      /^REPLAY / {complete=$2}
      END {
          if (t!=4096 || complete!=t || !drive) exit 1
          if ((safe && rise!=drive) || (!safe && rise==drive)) exit 1
          print drive,rise+0,t
      }' official.log >drive-rise-total.txt
done
cargo run --locked --manifest-path "$fixture/../../../Cargo.toml" --example check-compressed -- --timing-probes "$root"
