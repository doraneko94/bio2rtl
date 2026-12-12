"""Freeze three boot contracts, stimuli and upstream-checked machine listings."""
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'spec/acceptance'))
from build import build_images

CASES = ('bias_tick', 'commission', 'turn_port')
SAMPLES = [13, 0, 3, 9, 8, 15, 1, 7, 4, 12, 6, 2, 5, 11, 10, 14] * 2


def vectors(name, samples):
    value = {'bias_tick': 5, 'commission': 2, 'turn_port': 0}[name]
    data, oe = [], []
    for i, pins in enumerate(samples):
        enable = 15
        if name == 'bias_tick':
            value = (value + 3 + (pins & 1)) % 16
        elif name == 'commission':
            if i == 0:
                value = 8 | (pins % 8)
            else:
                value = (value + ((pins >> 3) & 1)) % 16
        else:
            value, enable = pins & 3, (pins >> 2) & 3
        data.append(value)
        oe.append(enable << 16)
    return dict(input=samples, data=data, oe=oe)


if __name__ == '__main__':
    upstream, out = map(Path, sys.argv[1:])
    build_images(HERE, upstream, out, CASES, SAMPLES, lambda n: vectors(n, SAMPLES)['data'])
    for name in CASES:
        (out / name / 'vectors.json').write_text(json.dumps(vectors(name, SAMPLES)) + '\n')
