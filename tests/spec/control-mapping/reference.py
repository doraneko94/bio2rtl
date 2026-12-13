"""Four sampled instruments. Zero initial state. Byte input, push-pull output at GPIO16 upwards."""
import random

WIDTH = {"inventory": 7, "expiry": 6, "serial_panel": 6, "window_sum": 8}


def stimulus():
    rng = random.Random(40261)
    return [0, 1, 3, 2, 7, 0, 128, 1, 1, 3, 7, 127, 255, 0] + [2] * 130 + [
        rng.randrange(256) for _ in range(192)
    ]


def outputs(name):
    q = held = n = 0
    for x in stimulus():
        if name == "inventory":
            # Calibrate to 37; concurrent receipt and issue cancel, even at wrap.
            q = 37 if x & 4 else (q + bool(x & 1) - bool(x & 2)) % 128
            yield q
        elif name == "expiry":
            # Reload the low five bits, otherwise a request consumes two units,
            # clamping at zero. Bit 5 reports exhaustion.
            q = x & 31 if x & 128 else max(0, q - 2) if x & 64 else q
            yield q | (32 if q == 0 else 0)
        elif name == "serial_panel":
            # Publish the previous six-bit window before accepting a new MSB.
            if x & 4:
                held = q
            if x & 2:
                q = (q >> 1) | ((x & 1) << 5)
            yield held
        else:
            # Report sum of accepted low nibbles at the fourth valid reading;
            # clear the running sum and sample count. Restart preserves last result.
            if x & 128:
                q = n = 0
            elif x & 64:
                q += x & 15
                n += 1
                if n == 4:
                    held, q, n = q, 0, 0
            yield held
