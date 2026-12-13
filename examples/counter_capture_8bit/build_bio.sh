#!/bin/sh
set -eu
cd "$(dirname "$0")"
: "${BIO_SIM:?set BIO_SIM to the absolute path of the official bio-sim checkout}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
as=${CROSS_COMPILE:-riscv64-linux-gnu-}
"${as}as" -march=rv32i -mabi=ilp32 program.S -o "$tmp/code.o"
"${as}ld" --no-relax -m elf32lriscv -Ttext=0 -e _start "$tmp/code.o" -o "$tmp/program.elf"
(cd "$tmp" && "${as}objdump" -d -M numeric,no-aliases program.elf) >program.dis
"${as}objcopy" -O binary -j .text "$tmp/program.elf" program.bin
PYTHONPATH="$BIO_SIM/sw" python3 - <<'PY'
from pathlib import Path
from bio_errata_check import scan_linked_code
import hashlib, json, subprocess, os
image = Path('program.bin').read_bytes()
issues = scan_linked_code(image, len(image))
if issues:
    raise SystemExit(str(issues))
Path('errata.json').write_text(json.dumps(dict(bytes=len(image), sha256=hashlib.sha256(image).hexdigest(),
    checker_commit=subprocess.check_output(['git','-C',os.environ['BIO_SIM'],'rev-parse','HEAD'],text=True).strip(),
    findings=issues), indent=2)+'\n')
PY
