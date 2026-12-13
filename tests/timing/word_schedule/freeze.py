"""Build independent arithmetic fixtures and record the post-link scanner results."""
from pathlib import Path
import json
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / 'spec/acceptance'))
from build import build_images

CASES = ('scramble', 'alternator', 'channels')
MASK = 2**32-1
SAMPLES = [0, 255, 1, 128, 17, 0, 4, 17]+[(i*73+11)%256 for i in range(48)]


def outputs(name):
    a, b = 0, 0
    for x in SAMPLES:
        if name == 'scramble':
            a ^= x
            for i in range(127):
                a = ((a*5+(i%7)+1) & MASK) ^ (a >> 9)
            value = a
        elif name == 'alternator':
            a = (a+x) & MASK
            for i in range(81):
                if i % 3 == 0:
                    a ^= a >> 5
                elif i % 3 == 1:
                    a = (a*17-3) & MASK
                else:
                    a = ((a ^ 71) + (a >> 11)) & MASK
            value = a
        else:
            a = (a+x) & MASK
            b ^= x
            for _ in range(63):
                a = (a+(a >> 7)+3) & MASK
                b = ((b << 3) ^ b ^ 11) & MASK
            value = a ^ (b >> 8)
        yield value & 65535


if __name__ == '__main__':
    upstream, dst = map(Path, sys.argv[1:])
    build_images(HERE, upstream, dst, CASES, SAMPLES, outputs)
    for name in CASES:
        (dst/name/'vectors.json').write_text(json.dumps(dict(input=SAMPLES, data=list(outputs(name))))+'\n')
