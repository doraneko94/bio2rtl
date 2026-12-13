"""Materialize independently specified sample traces and check linked BIO words."""
import json
from pathlib import Path
import random
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'acceptance'))
from build import build_images

CASES = ('bin_adjust', 'wire_tap', 'intermittent', 'run_record')
WIDTH = (5, 4, 1, 5)
rng = random.Random(19073)
samples = [0, 3, 7, 2, 1, 1, 1, 3, 5, 1, 0, 0] + [1]*38 + [2]*38 + [rng.randrange(16) for _ in range(80)]

def trace(case):
    a = b = 0
    words = []
    for x in samples:
        if case == 'bin_adjust':
            a = 21 if x & 8 else (a + bool(x&4) - bool(x&1)) % 32
            value = a
        elif case == 'wire_tap':
            if x & 1: b = a
            if x & 8: a = (a * 2 + bool(x&4)) % 16
            value = b
        elif case == 'intermittent':
            a = ((2*a) + bool(x&2)) % 128
            if a == 127 or not a: b = int(bool(a))
            value = b
        else:
            if x & 1: a = min(31, a + 1)
            else:
                if x & 8: b = a
                a = 0
            value = b
        words.append(value)
    return words

if __name__ == '__main__':
    sim, temp = map(Path, sys.argv[1:])
    build_images(HERE, sim, temp, CASES, samples, trace)
    for case in CASES:
        (HERE/'listings'/f'{case}.dis').write_bytes((temp/case/'program.dis').read_bytes())
    (HERE/'manifest.json').write_bytes((temp/'manifest.json').read_bytes())
    (HERE/'vectors.json').write_text(json.dumps(dict(inputs=samples, outputs={n:trace(n) for n in CASES}))+'\n')
