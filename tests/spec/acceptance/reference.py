"""Frozen board-level acceptance contract. Bits 0..7 are inputs, result starts at GPIO16.
One coherent input byte per quantum; result follows that sample. All state starts at zero.
The reserve case is kept out of the initial comparison.
"""
import random

WIDTH = dict(batch_meter=16, position=12, dose_remaining=8, pulse_peak=8,
             interval_alarm=8, serializer=1, delimiter=1, contacts=1,
             window_trip=1, watchdog=1, lane_interlock=2, mixer=16, parity_reserve=1, activity_reserve=1, alarm_reserve=1)


def stimulus():
    rng = random.Random(382671)
    return [0, 255, 0, 1, 1, 0, 3, 4, 4, 4, 128, 127, 0] + [
        rng.randrange(256) for _ in range(192)] + [0, 1] * 32 + [0] * 32


def outputs(name):
    a = b = prev = 0
    for x in stimulus():
        rise = x & ~prev
        if name == "batch_meter":
            a = 0 if x & 128 else (a + bool(rise & 1 and x & 2)) % 65536
        elif name == "position":
            if rise & 1:
                a = (a + (-1 if x & 2 else 1)) % 4096
        elif name == "dose_remaining":
            a = (x & 63) + 9 if x & 128 else max(0, a - bool(rise & 64))
        elif name == "pulse_peak":
            if x & 1:
                a = min(255, a + 1)
            else:
                b = max(b, a)
                a = 0
        elif name == "interval_alarm":
            a = min(255, a + 1)
            if rise & 4:
                b, a = a, 0
        elif name == "serializer":
            if x & 128:
                a = ((x & 127) << 8) | 165
            elif rise & 64:
                a = (a * 2) % 65536
        elif name == "delimiter":
            a = ((a << 1) | (x & 1)) % 128
        elif name == "contacts":
            a = ((a << 1) | (x & 1)) % 32
            if a in (0, 31):
                b = int(a == 31)
        elif name == "window_trip":
            if x < 37 or x > 192:
                a = 1
            elif 75 <= x <= 157:
                a = 0
        elif name == "watchdog":
            a = 0 if x & 8 else min(23, a + 1)
        elif name == "lane_interlock":
            if x & 128:
                a = 0
            elif not a:
                a = 1 if x & 1 else 2 if x & 2 else 0
        elif name == "mixer":
            a ^= x
            for i in range(194):
                a = (((a * 9) & 0xffffffff) ^ (i % 13 + 1))
                a ^= a >> 7
        elif name == "alarm_reserve":
            a = 0 if x & 128 else int(bool(a or (x & 3) == 3))
        elif name == "activity_reserve":
            a = 5 if x != prev else max(0, a-1)
        elif name == "parity_reserve":
            a = (x & 15).bit_count() % 2
        else:
            raise KeyError(name)
        prev = x
        result = b if name in ("pulse_peak", "interval_alarm", "contacts") else a
        if name == "serializer":
            result = a >> 15
        if name == "delimiter":
            result = int(a == 0x59)
        if name == "activity_reserve":
            result = int(a != 0)
        if name == "watchdog":
            result = int(a == 23)
        yield result & ((1 << WIDTH[name]) - 1)
