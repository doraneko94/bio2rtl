# Clocked arithmetic tests

The three independent oracles in freeze.py specify modulo-2^32 state. Each enabled sample consumes GPIO[7:0] and stages the low 16 bits of the result on GPIO[31:16]. Publication uses the preceding stage. Restart initializes state and staged DATA to zero, with the high 16 output lanes enabled. Inputs may change on every intervening clock. The evaluation clock is 25 MHz with one sample per 16,384 clocks.

* scramble applies 127 rounds of multiply by five, addition of a periodic bias and XOR with the *old* value shifted right nine.
* alternator uses three different transforms in order over 81 steps.
* channels retains two independent words and combines one with the high bits of the other only for publication.

The fixed vectors include consecutive equal inputs, zero and all input bits set. Proofs must also cover arbitrary sampled input and prior reachable state.

The assembler, upstream workaround and linked-text check are development tools. To reproduce the three frozen images and observations, set `BIO_SIM` to the bio-sim checkout recorded in `manifest.json` and `BIO_APB_SIM` to its built APB simulator. Run from the repository root.

```sh
python3 tests/timing/word_schedule/freeze.py "$BIO_SIM" build/word-fixtures
cmp tests/timing/word_schedule/manifest.json build/word-fixtures/manifest.json
PYTHONPATH=tests/timing/word_schedule python3 - "$BIO_APB_SIM" <<'PY'
from pathlib import Path
import sys
from freeze import CASES, SAMPLES, outputs
from observe import compare_pads
for case in CASES:
    image = Path('build/word-fixtures', case).resolve()
    result = compare_pads(image, Path(sys.argv[1]).resolve(), SAMPLES, list(outputs(case)), 16, q=16384)
    print(case, result)
    assert result['status'] == 'PASS'
PY
```

The machine specifications, vectors and listings were frozen in commit `65209f4374cd6d7e89aa6486cb3703c2fd1b5e1c`. [Evaluation commands and measured circuits](../../../docs/word-scheduling/README.md)
