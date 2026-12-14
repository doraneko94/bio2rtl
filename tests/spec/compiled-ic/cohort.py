"""Fixed test inputs and an independent, sample-indexed GPIO oracle."""
from dataclasses import dataclass
from pathlib import Path
from random import Random

HERE = Path(__file__).resolve().parent
BIO_SIM_REVISION = '7e9c9615e1c900c7ddae1c4645a87078b217abc3'


@dataclass(frozen=True)
class Case:
    name: str
    group: str
    family: str
    width: int
    form: str
    layout: int
    fault: str

    @property
    def serial(self):
        return self.family.startswith("serial") or self.family == "mailbox"

    @property
    def clamp(self):
        return self.family.endswith("clamp")

    @property
    def mask(self):
        return (1 << self.width) - 1

    def pins(self):
        if self.serial:
            # DATA, SHIFT, STORE, RUN (or LOAD_n), TICK (or TX clock)
            controls = [(7, 4, 9, 15, 6), (1, 2, 3, 11, 12), (20, 26, 8, 30, 14),
                        (28, 17, 10, 0, 29)][self.layout]
            output = [24, 16, 4, 22][self.layout]
            free = [p for p in range(32) if p not in controls and p != output]
            return controls, [], ([output, *free[:self.width-1]] if self.clamp else [output])
        # Disjoint buses with three different bit-to-pad relationships.
        data = list(range(self.width))
        result = list(range(self.width, self.width * 2 if self.clamp else self.width + 1))
        def relocate(p):
            return [(p + 2) % 32, (p + 11) % 32, (p ^ 3), (5 * p + 3) % 32][self.layout]
        return (None, None, None, relocate(30), relocate(31)), list(map(relocate, data)), list(map(relocate, result))

    def header(self):
        controls, inputs, outputs = self.pins()
        lines = [f'#define WIDTH {self.width}', f'#define MASK {self.mask}u',
                 f'#define SERIAL {int(self.serial)}', f'#define CLAMP {int(self.clamp)}',
                 f'#define FORM_{self.form.upper()} 1']
        if self.fault != '-':
            lines.append(f'#define FAULT_{self.fault.upper()} 1')
        for role, p in zip(('DATA','SHIFT','STORE','RUN','TICK'), controls):
            if p is not None:
                lines.append(f'#define {role} (1u << {p})')
        mask = sum(1 << p for p in [*controls,*inputs] if p is not None)
        lines += [f'#define INPUTS {mask}u', f'#define OUTPUTS {scatter(self.mask, outputs)}u']
        for name, pairs in [('read_bus', enumerate(inputs)), ('publish', zip(outputs, range(len(outputs))))]:
            terms = [f'(((x >> {source}) & 1u) << {dest})' for dest,source in pairs]
            if terms:
                lines.append(f'static inline unsigned {name}(unsigned x) {{ return ' + ' | '.join(terms) + '; }')
        return '\n'.join(lines) + '\n'

    def packages(self):
        if self.family == "mailbox":
            return {"SN74HC595N": 1, "SN74HC165N": 1}
        digits = (self.width + 3) // 4
        parts = {"CD74HC283E": digits, "SN74HC273N": (self.width + 7) // 8}
        if self.serial:
            parts["SN74HC595N"] = 1
        parts["SN74HC157N" if self.clamp else "SN74HC175N"] = digits if self.clamp else 1
        return parts

    def transfer(self):
        (data, shift, store, run, tick), inputs, outputs = self.pins()
        source = dict(serial=data, shift=shift, store=store, width=self.width)
        if self.family == 'mailbox':
            return {'Serial': dict(source, load_n=run, read=tick, output=outputs[0])}
        update = dict(clear_n=run, tick=tick, operand=source if self.serial else inputs)
        if self.clamp:
            return {'Clamp': dict(update, outputs=outputs)}
        return {'Carry': dict(update, output=outputs[0])}


def cases():
    lines = [line for name in ('cases.tsv', 'confirmation.tsv', 'independent.tsv')
             for line in (HERE / name).read_text().splitlines()]
    for i, line in enumerate(line for line in lines if line and not line.startswith('#')):
        group, family, width, form, layout, fault = line.split()
        yield Case(f'image_{i:03}', group, family, int(width), form, int(layout), fault)


def scatter(value, pins):
    return sum(((value >> i) & 1) << pin for i,pin in enumerate(pins))


def gather(value, pins):
    return sum(((value >> pin) & 1) << i for i,pin in enumerate(pins))


def observations(case):
    controls, inputs, outputs = case.pins()
    data, shift, store, run, tick = [1 << p if p is not None else 0 for p in controls]
    vectors = [run, 0, run]
    def serial(word, commit=True):
        for i in reversed(range(case.width)):
            base = run | (data if (word >> i) & 1 else 0)
            vectors.extend([base, base | shift, base])
        if commit:
            vectors.extend([run, run | store, run])
    if case.serial:
        serial(0)
    vectors.extend([0, run])  # all three mailbox banks now trained
    trained = len(vectors) - 1
    rng = Random(813311 + case.width)
    # Include zero after reset, exact maximum, overflow, a clean falling carry,
    # and settings that propagate across each interior carry boundary.
    for word in [0, case.mask, 1, 1, 0, case.mask, case.mask,
                 *(1 << i for i in range(case.width)), *(rng.randrange(case.mask + 1) for _ in range(12))]:
        if case.serial:
            serial(word, commit=False)
            vectors.extend([run, run | tick, run])  # incomplete/unlatched setting
            vectors.extend([run | store, run])
        base = run | scatter(word, inputs)
        if case.family == "mailbox":
            vectors.extend([0,run])  # transparent load
        for _ in range(2 if case.family != 'mailbox' else case.width + 1):
            vectors.extend([base, base | tick, base])
    vectors.extend([0, run])
    previous = rx = held = value = output = 0
    expected = []
    for pins in vectors:
        rise = pins & ~previous
        if case.family == 'mailbox':
            if not pins & run:
                value = held
            elif rise & tick:
                value = (value * 2) % (case.mask + 1)
            output = value >> (case.width - 1)
        elif not pins & run:
            value = output = 0
        elif rise & tick:
            total = value + (held if case.serial else gather(pins, inputs))
            if case.clamp:
                value = output = min(case.mask, total)
            else:
                output, value = divmod(total, case.mask + 1)
        if rise & store:
            held = rx
        if rise & shift:
            rx = (rx * 2 + bool(pins & data)) % (case.mask + 1)
        expected.append(scatter(output, outputs))
        previous = pins
    return vectors, expected, scatter(case.mask, outputs), trained
