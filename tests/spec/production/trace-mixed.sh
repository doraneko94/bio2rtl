#!/usr/bin/env bash
# Instrument the selected generated startup for the serial packed comparison.
# Keep this separate from the unmodified linked binaries used for timing.
set -euo pipefail
report=$(realpath "$1")
out=$(realpath -m "$2")
board=$3
mkdir -p "$out/src"
python3 - "$report" "$out/src" "$board" <<'PY'
import json, sys
from pathlib import Path
report, out = map(Path, sys.argv[1:3])
r=json.loads((report/'report.json').read_text())
chip = {'pico':'RP2040','pico2':'RP2350A'}[sys.argv[3]]
c=next(c for c in r['allocation']['configurations'] if c.get('partition_mode')=='packed PIO' and c['devices']=={chip:1} and not c['unassigned'])
assert 22 not in c['assignments'][0]['gpio_bio_to_pico'].values()
src=(report/c['pico_sdk_startup_c']).read_text()
for before,after in [
    ('gpio_init_mask(', 'gpio_init(22); gpio_set_dir(22, true); gpio_init_mask('),
    ('uint32_t pads=gpio_get_all();','sio_hw->gpio_set=1u<<22; uint32_t pads=gpio_get_all();'),
    ('        publish();','        publish(); sio_hw->gpio_clr=1u<<22;')]:
    assert src.count(before)==1, before
    src=src.replace(before,after)
(out/'service.c').write_text(src)
for f in report.glob('*.pio'):
    (out/f.name).write_bytes(f.read_bytes())
PY
cmake -S tests/spec/pico -B "$out" -G Ninja -DPICO_BOARD="$board" \
  -DALLOCATION_C="$out/src/service.c" -DSAMPLE_DIV=2 -DSAMPLE_COUNTS=60000
cmake --build "$out" --target measure --parallel 4
