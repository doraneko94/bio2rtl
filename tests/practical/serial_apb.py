"""Replay every PDM setting on the stock APB simulator in bounded independent runs."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from functools import partial
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'examples/serial_pdm_8bit'))
from reference import RUN, TICK, model, serial


def check_settings(first, image, simulator, out, loader_timing):
    path = out / f'level-{first:03}'
    path.mkdir(parents=True, exist_ok=True)
    pins = []
    for level in range(first, first + 8):
        pins.append(0)  # Clear residue and output before each independently loaded setting.
        pins.extend(serial(level))
        for _ in range(256):
            pins.extend((RUN | TICK, RUN))
    expected = list(model(pins))
    ticks_per_batch = 0
    offset = 0
    for level in range(first, first + 8):
        start = offset + 1 + len(list(serial(level)))
        assert sum(value >> 16 for value in expected[start:start + 512:2]) == level
        offset = start + 512
        ticks_per_batch += 256
    vectors = path / 'vectors.json'
    vectors.write_text(json.dumps(dict(input=pins, expected_data=expected, oe=1 << 16)))
    # The bench TICK has 25 nominal 20-us Quantum periods in each half-cycle.
    timing = ['--quantum-hz', '50000', '--hold-quanta', '25'] if loader_timing else []
    subprocess.run([sys.executable, ROOT / 'examples/simulate_demo.py', image, vectors,
                    simulator, path, '--divider', '200', *timing], check=True)
    return ticks_per_batch


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ('image', 'simulator', 'out'):
        p.add_argument(arg, type=Path)
    p.add_argument('--jobs', type=int, default=1)
    p.add_argument('--loader-timing', action='store_true', help='50 kHz Quantum and 1 kHz TICK')
    args = p.parse_args()
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        total = sum(pool.map(partial(check_settings, image=args.image.resolve(),
                                     simulator=args.simulator.resolve(), out=args.out,
                                     loader_timing=args.loader_timing),
                             range(0, 256, 8)))
    print(f'{total} official APB output bits verified across 256 settings')


if __name__ == '__main__':
    main()
