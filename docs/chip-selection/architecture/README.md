# Functional decomposition and replay

The diagram column counts nodes and directed signals at the displayed level. The logic column counts nodes in the sampled port graph. The initialized check covers retained words and pad publication where a sampled miter exists.

| Input | Diagram (nodes / signals) | Sampled logic nodes | Sampled connections | Initialized graph |
|---|---|---:|---:|---|
| Event divider | [Circuit](divider4.svg) (3 / 2) | 0 | 0 | NO_SAMPLED_MITER |
| Three independent functions | [Circuit](../parallel/architecture.svg) (15 / 14) | 44 | 65 | PASS |
| Six-bit capture | [Circuit](../hold6/architecture.svg) (23 / 18) | 31 | 45 | PASS |
| Live duty setting | [Circuit](../pwm/architecture.svg) (7 / 6) | 23 | 31 | PASS |
| Pulse width | [Circuit](../meter/architecture.svg) (14 / 13) | 44 | 71 | PASS |
| Serial receiver | [Circuit](development-8.svg) (20 / 55) | 58 | 96 | PASS |
| Save and clear | [Circuit](window.svg) (9 / 11) | 39 | 61 | PASS |
| Complementary PWM | [Circuit](complementary.svg) (5 / 4) | 35 | 48 | PASS |
| Interlock | [Circuit](development-7.svg) (10 / 18) | 32 | 41 | PASS |
| I²C GPIO target | [Circuit](i2c.svg) (6 / 7) | 0 | 0 | NO_SAMPLED_MITER |
| Nonlinear filter | [Circuit](filter.svg) (7 / 14) | 1386 | 2763 | TIMEOUT |

An event divider and the I²C probe have separate event-model evidence. The nonlinear filter has a dependency graph and a timed-out whole-transfer proof. A partial read-to-read graph does not establish a once-per-Quantum execution schedule.

[All 36 frozen inputs and eight focused replays](summary.json) · [Physical placements and full reports](../README.md)

From the repository root, reproduce the inventory with:

```sh
python3 tests/spec/circuits/architectures.py target/release/bio2rtl build/architecture-replay --prove-with "$(command -v yosys)"
```
