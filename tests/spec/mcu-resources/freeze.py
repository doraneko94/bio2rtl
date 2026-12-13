"""Build the fixed images with the official post-link checker and materialize the reference."""
import json
from pathlib import Path
import random
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'acceptance'))
from build import build_images
from observe import compare_pads

WIDTH = {'dual_meter': 7, 'beacon_stamp': 4, 'mailbox': 5, 'dose_blend': 6}


def outputs(name, samples):
    a = b = previous = 0
    for x in samples:
        if name == 'dual_meter':
            a = (a + bool(x & 1 and not previous & 1)) % 8
            b = (b + bool(x & 4)) % 16
            value = a | (b << 3)
        elif name == 'beacon_stamp':
            if x & 2 and not previous & 2:
                b = a
            a = (a + 1) % 8
            value = (b << 1) | int(a < 2)
        elif name == 'mailbox':
            if x & 4:
                b = a ^ 17
            if x & 2 and not previous & 2:
                a = ((a << 1) | (x & 1)) % 32
            value = b
        elif name == 'dose_blend':
            if x & 8:
                a = (a + (x & 7) * 3 + 1) % 64
            else:
                a >>= 1
            value = a
        yield value
        previous = x


if __name__ == '__main__':
    sim_source, folder, binary = (Path(x).resolve() for x in sys.argv[1:])
    rng = random.Random(99813)
    samples = [0, 15, 15, 0, 6, 3, 13, 8] + [7] * 20 + [rng.randrange(16) for _ in range(132)]
    build_images(HERE, sim_source, folder, WIDTH, samples, lambda n: list(outputs(n, samples)))
    vectors = dict(inputs=samples, expected={n:list(outputs(n,samples)) for n in WIDTH})
    observed = {}
    for n, bits in WIDTH.items():
        (HERE/'listings'/f'{n}.dis').write_bytes((folder/n/'program.dis').read_bytes())
        observed[n] = compare_pads(folder/n, binary, samples, vectors['expected'][n], bits)
    (HERE/'manifest.json').write_bytes((folder/'manifest.json').read_bytes())
    (HERE/'vectors.json').write_text(json.dumps(vectors)+'\n')
    (folder/'official.json').write_text(json.dumps(observed,indent=2)+'\n')
    print(observed)
    if any(row['status'] != 'PASS' for row in observed.values()):
        raise SystemExit(1)
