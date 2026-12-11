# Selecting a semiconductor from a BIO image

Run `bio2rtl spec program.dis` and open `build/spec/report.html`. The JSON field `semiconductor_selection` contains the same requirements, small-IC candidates, MCU specifications, implementation evidence and open conditions. The SVG shows the BIO functions and their connections. The regular CLI uses the embedded catalog and runs offline.

| BIO | Extracted requirement | Practical candidate and limits |
|---|---|---|
| [Clock divider](divider4/README.md) | Divide by four on rising input edges with the recovered initial phase | One PIO state machine on RP2040 or RP2350A. The SN74HC393 clocks on falling edges and its native reset phase differs. |
| [I²C GPIO expander](i2c/README.md) | Seven qualified event classes, four external pads, target address 0x42, direction/output/input selectors 0/1/2 | TCA9534 and MCP23008 use 0x20–0x27 and different register maps. Programmable target peripherals on AVR32DA28, STM32G031K8, RP2040 and RP2350A can supply the bus interface. Register service, interrupt latency, reset behavior and pad timing need validation. |
| [Saturating counter](../chip-selection/functional-mapping/tally/report.html) | Five-bit saturating count, falling-edge detector, prior-value publication | Two cascaded SN74HC163 packages implement the enabled state update. External event, terminal-count control and pad publication remain open. AVR32DA28 can service an estimated 5,602 samples/s at the modeled 4 MHz setting. |
| [Six-bit minimum and maximum](../chip-selection/functional-mapping/extrema/report.html) | Two independent six-bit states and nineteen pins | Either state can use two CD74HC85 comparators, three SN74LV157A multiplexers and one SN74LV273A register. The two rows represent different state owners. RP2040 and RP2350A have complete conditional CPU schedules. |
| [Nonlinear filter](filter/selection.html) | 4,076-byte input BIO, nine pins, eight retained internal state bits, a much larger arithmetic workspace | The RP2040 worker uses a modeled 26,281 cycles/sample and reserves 110,648 bytes of SRAM including code. Its conditional ceiling is 4,566 samples/s. The RP2350A schedule gives 3,178 samples/s. [Diagram](filter/architecture.svg). |
| [Periodic output and two counters](../chip-selection/parallel/README.md) | Independent counters, a periodic output and registered publication | The smallest conditional whole assembly uses an LTC6900, two SN74LV273A, an SN74LV393A and an SN74LVC1G74. Input timing, reset implementation and electrical qualification remain open. |

A fixed-function chip can cover a single state or a control predicate while other functions still require implementation. The JSON gives its configuration index and outstanding assignments. The search considers up to nine dedicated IC packages. MCU entries distinguish a conditional modeled implementation, a bus-service design candidate, a measured resource shortfall and insufficient evidence. A failed single-port mapping leaves other implementations on the same MCU open. Program length in BIO bytes, retained state bits, native code reservation and total worker storage are separate quantities.

## Verification and reproduction

The [frozen 44-input results](evaluation.json) retain the original 29 probes and their scoring rules. The new size bands count the smallest returned configuration with a width-correct assignment to a probe root, including single auxiliary logic functions. The whole-assembly count uses complete initialized output coverage and the package timing screen. Across 29 probes there are four smallest one-package covers (all auxiliary logic), two using two or three packages, and two using four to nine. The initialized counter/periodic assembly is the sole whole-BIO candidate among the 44 inputs. Of 44 inputs, 39 have a conditional MCU implementation and one additional input has a programmable bus-service design. All 26 product/input pairs exceeding the package GPIO count were excluded. The [regression results](verification.json) record the scopes of sampled induction, conditional event transfer, the strict finite startup oracle and FPGA/ASIC checks. The [Quantum study](quantum/README.md) records the four original and separately repaired binaries, the official tools and an intentional-wait control.

```sh
cargo build --release --locked
target/release/bio2rtl spec docs/semiconductor-selection/filter/program.dis -o build/filter
target/release/bio2rtl spec tests/spec/selection/contact_state.dis -o build/contact
python3 tests/spec/circuits/architectures.py target/release/bio2rtl build/selection-run --prove-with "$(command -v yosys)"
python3 tests/spec/circuits/partition.py "$(command -v yosys)" build/selection-run/filter
python3 tests/spec/selection/counter.py build/selection-run/held-out/5 "$(command -v yosys)"
python3 tests/spec/circuits/prove_expansion.py "$(command -v yosys)" build/selection-run/held-out/11 --mutations
python3 tests/spec/selection/evaluate.py build/selection-run build/selection-run/evaluation.json
python3 tests/spec/selection/publish.py build/selection-run docs
```

The validation commands require developer tools. The separate [two-contact program](../../tests/spec/selection/contact_state.S) has an [independent C pin reference](../../tests/spec/selection/contact_reference.c). The full filter HTML and JSON regenerate from the published input. Only its small selection extract and overview are stored here.

The full previous placer, package proofs, evaluation scripts and large-board examples are available together on the [archive branch](https://github.com/doraneko94/bio2rtl/tree/archive/bio2spec-discrete-synthesis-a589dda) at the [archived commit](https://github.com/doraneko94/bio2rtl/tree/a589dda2cb118433626e394c38cd777d5af87d1b). The active development and extension rules are in the [maintenance guide](../BIO2SPEC_SELECTION.md).
