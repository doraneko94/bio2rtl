"""Freeze independent transfer specifications before scheduling changes."""
from pathlib import Path
import json
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'spec/acceptance'))
from build import build_images

CASES = ('dual_lane', 'quota_gate', 'turnaround')
STIMULI = [0, 1, 8, 15, 6, 6, 4, 9, 2, 7, 10, 3, 13, 12, 5, 11] * 2

def vectors(case):
    a, b, quota = 1, 2, 7
    data, oe = [], []
    for x in STIMULI:
        enable = 15
        if case == 'dual_lane':
            a = (a + (x & 3)) % 4
            b = (b ^ (x >> 2)) & 3
            out = a | (b << 2)
        elif case == 'quota_gate':
            quota = (quota - 1) % 16 if x & 8 else (quota + (x & 3)) % 16
            out = quota
        else:
            out = (x ^ 9) & 15
            enable = (x >> 1) & 7
        data.append(out)
        oe.append(enable << 16)
    return dict(input=STIMULI, data=data, oe=oe)

if __name__ == '__main__':
    upstream, out = map(Path, sys.argv[1:])
    build_images(HERE, upstream, out, CASES, STIMULI, lambda n: vectors(n)['data'])
    for case in CASES:
        (out / case / 'vectors.json').write_text(json.dumps(vectors(case)) + '\n')
