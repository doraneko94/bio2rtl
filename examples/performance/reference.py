"""Independent sample oracle and deterministic fixture stimulus. GPIO words use the board pin map."""
import json
from pathlib import Path

BUS = [16, 17, 18, 19, 23, 24, 26, 27]
TOTAL = [3, 4, 5, 12, 6, 7, 8, 9]
CASES = ("pulse_density_8bit", "saturating_integrator_8bit", "serial_mailbox_8bit")


def scatter(x, pins):
    return sum(((x >> bit) & 1) << pin for bit, pin in enumerate(pins))


def pack(x, pins):
    return sum(((x >> pin) & 1) << bit for bit, pin in enumerate(pins))


def sequence(name):
    if name != CASES[2]:
        yield 0
        for k in [0, 50, 50, 50, 50, 50, 50, 0, 255, 128, 1, 254, 2, 64, 192] * 2:
            level = scatter(k, BUS)
            for controls in [4, 6, 6, 4]:
                yield level | controls
        yield 2
        yield 6
        yield 4
        yield 6 | scatter(1, BUS)
        return
    # RX_DATA=1, RX_CLK=2, COMMIT=3, LOAD_n=11, TX_CLK=12. Idle load high.
    idle = 1 << 11
    def receive(byte, bits=8, tx=False):
        for bit in range(7, 7-bits, -1):
            base = idle | ((byte >> bit & 1) << 1)
            yield from (base, base | 4 | (1 << 12 if tx else 0), base)
    def pulse(pin):
        yield from (idle, idle | (1 << pin), idle)
    def load():
        yield from (idle, 0, 0, idle)
    yield idle
    yield from receive(0)
    yield from pulse(3)
    yield from load()
    yield from receive(0xa5)
    yield from pulse(3)
    yield from load()
    for _ in range(3): yield from pulse(12)
    yield from receive(0x3c)
    yield from pulse(3)
    for _ in range(6): yield from pulse(12)
    for _ in range(2):
        yield from load()
        yield from receive(0x96, tx=True)
        yield from pulse(12)
    yield from pulse(3)
    yield from load()


def vectors(name, levels=None):
    old = 1 << 11 if name == CASES[2] else 0
    acc = output = rx = committed = tx = 0
    inputs, data = [], []
    pins = [16] if name == CASES[2] else [3] if name == CASES[0] else TOTAL
    for sample in (sequence(name) if levels is None else levels):
        rising = sample & ~old
        if name == CASES[2]:
            rx_old, bank_old = rx, committed
            if rising & 4: rx = (2 * rx + ((sample >> 1) & 1)) % 256
            if rising & 8: committed = rx_old
            if not sample & 2048: tx = bank_old
            elif rising & 4096: tx = (2 * tx) % 256
            output = tx >> 7
        elif not sample & 4:
            acc = output = 0
        elif rising & 2:
            total = acc + pack(sample, BUS)
            if name == CASES[0]:
                output, acc = divmod(total, 256)
            else:
                acc = output = min(255, total)
        inputs.append(sample)
        data.append(scatter(output,pins))
        old = sample
    return dict(input=inputs, expected_data=data, oe=scatter((1<<len(pins))-1,pins))


if __name__ == "__main__":
    for name in CASES:
        p = Path(__file__).parent / name / "vectors.json"
        p.write_text(json.dumps(vectors(name), separators=(",", ":"))+"\n")
