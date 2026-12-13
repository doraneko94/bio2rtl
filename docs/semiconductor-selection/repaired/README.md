# Four errata-qualified BIO inputs

These inputs use the assembly rewrite and post-link check from the pinned official main. The original 44-input suite keeps its bytes and scores. Each original has an implicit Quantum operand at an immediate field. The report for those bytes describes conditional behavior at a retired GPIO read. Each rewritten input exposes a one-Quantum sample transfer. The BIO alone supplies no absolute sample frequency here.

| Input | Retained internal bits before / after | Example recovered operation | Corrected Q=256 pin comparison |
|---|---:|---|---|
| [development/5](development-5.dis) | 32 / 32 | Word transfer and equality tests | 512 samples pass |
| [held-out/2](held-out-2.dis) | 41 / 41 | Eight-bit serial shift and conditional storage | 512 samples pass |
| [held-out/4](held-out-4.dis) | 3 / 3 | Three old contact samples and the current input | 512 samples pass |
| [independent/7](independent-7.dis) | 8 / 8 | Two enabled four-bit storage transfers | 512 samples pass |

All four original Q=256 comparisons with independent C failed. For the rewritten inputs, the GPIO operand advanced 512 times at each of Q=255, 256 and 257. The C pin comparison covers Q=256. The [before/after JSON](selection.json) records machine digests, cuts, conditions, parts, MCU decisions and timing for each image.

Run the ordinary CLI on any linked listing above. To rebuild the cohort, follow the [RTL replay instructions](../quantum/README.md), then run the following command.

```sh
python3 tests/spec/selection/repaired_set.py build/quantum-study build/qualified-listings
```
