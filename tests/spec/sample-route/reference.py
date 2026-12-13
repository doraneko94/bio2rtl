"""Three independent sampled instruments. All state starts at zero.
GPIO0..7 form the sampled byte. GPIO16 upward publishes the result after each sample.
credit: bit7 reloads 45 credits; bit6 consumes one if available, otherwise hold.
queue_flags: sticky alarms on bits 0..3, bit7 acknowledges all prior alarms;
arriving alarms have priority over acknowledgement in the same sample.
travel: signed movement per sample (bit0 advance, bit1 retract); simultaneous
requests cancel. Publish the low nine bits of the accumulated position.
"""
import random

WIDTH = {"credit": 6, "queue_flags": 4, "travel": 9}


def stimulus():
    rng = random.Random(170912)
    return [128] + [64] * 47 + [143, 128, 131, 3, 0] + [2] * 8 + [
        rng.randrange(256) for _ in range(224)
    ]


def outputs(name):
    value = 0
    for byte in stimulus():
        if name == "credit":
            value = 45 if byte & 128 else max(0, value - bool(byte & 64))
        elif name == "queue_flags":
            value = (byte & 15) | (0 if byte & 128 else value)
        elif name == "travel":
            value = (value + (byte & 1) - ((byte >> 1) & 1)) % 512
        else:
            raise KeyError(name)
        yield value
