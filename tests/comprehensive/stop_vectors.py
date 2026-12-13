"""Serial PDM stop with the last carry high, followed by reset and a zero-level update."""
import json
import sys
from pathlib import Path

def vectors():
    data, shift, latch, run, tick, out = (1<<i for i in (1,2,3,11,12,16))
    pins, expected = [], []
    led = 0
    def apply(value):
        pins.append(value)
        expected.append(led)
    def load(level):
        for i in reversed(range(8)):
            word = run | (data if level >> i & 1 else 0)
            for sample in (word, word|shift, word):
                apply(sample)
        apply(run|latch)
        apply(run)
    def update(bit):
        nonlocal led
        led = out if bit else 0
        apply(run|tick)
        apply(run)
    apply(0)
    load(255)
    update(0)
    update(1)
    for _ in range(8):
        apply(run)
    led = 0
    apply(0)
    apply(run)
    update(0)
    update(1)
    load(0)
    update(0)
    return dict(input=pins,expected_data=expected,oe=out)

if __name__=='__main__':
    Path(sys.argv[1]).write_text(json.dumps(vectors())+'\n')
