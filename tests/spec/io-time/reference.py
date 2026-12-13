"""Pad values after each acquisition. Reset initializes all retained words to zero."""
WIDTH = {"gray_delta": 4, "sticky_difference": 4, "pair_balance": 5, "snapshot_sum": 6}


def stimulus():
    state = 177
    result = [0, 255, 255, 0, 49, 49, 17, 33, 0, 16, 32, 48]
    for _ in range(256):
        state = (109 * state + 89) % 256
        result.append(state)
    return result


def outputs(name):
    previous = value = saved = 0
    for pad in stimulus():
        x = pad & 15
        enable, clear = pad & 16, pad & 32
        if name == "gray_delta":
            value = (x ^ (x >> 1)) ^ previous
            previous = x
        elif name == "sticky_difference":
            if clear:
                value = 0
            elif enable:
                value |= previous ^ x
            previous = x
        elif name == "pair_balance":
            value = (value + int(bool(enable)) - 2 * int(bool(clear))) % 32
        elif name == "snapshot_sum":
            if enable:
                saved = value
            value = 0 if clear else (value + x) % 64
        yield saved if name == "snapshot_sum" else value
