"""Independent sample oracle. Simultaneous edges consume the previous register banks."""
from pathlib import Path
import json

RUN, TICK, LATCH, SHIFT, DATA = 2048, 4096, 8, 4, 2

def serial(byte):
    for i in reversed(range(8)):
        v = RUN | (DATA if byte >> i & 1 else 0)
        yield from (v, v | SHIFT, v)
    yield from (RUN | LATCH, RUN)

def samples():
    yield 0
    for v in (0, 128, 64, 192, 255, 1):
        yield from serial(v)
        for _ in range(10):
            yield from (RUN | TICK, RUN)
    # Reception and modulation can overlap; staging must survive a functional clear.
    yield from (RUN | SHIFT | DATA | TICK, RUN, RUN | LATCH | SHIFT | TICK, 0,
                SHIFT | DATA, 0, RUN, RUN | TICK, RUN)

def model(inputs):
    previous = shift = level = residue = output = 0
    for pins in inputs:
        edges = pins & ~previous
        if not pins & RUN:
            output = residue = 0
        elif edges & TICK:
            output, residue = divmod(residue + level, 256)
        if edges & LATCH:
            level = shift
        if edges & SHIFT:
            shift = (shift * 2 + bool(pins & DATA)) % 256
        yield output << 16
        previous = pins

if __name__ == "__main__":
    v = list(samples())
    Path(__file__).with_name('vectors.json').write_text(json.dumps(dict(input=v,expected_data=list(model(v)),oe=65536))+'\n')
