# Connecting functional cells to a complete package netlist

[Follow-up measurements for event-driven GPIO and partitioned package boards](event-placement/README.md)

The same numbered circuit now drives state feedback, residual combinational consumers and registered GPIO publication. The [per-input results](evaluation.json) include the 44 machine digests, each digital board, the number of distinct connected nets and pin endpoints, search counts, wall time and peak RSS. Unassigned counts measure missing logical connections at the settled post-reset sample. A net can reach several pins. The net counts include supplies and clock/reset distribution.

| Input | Numbered board | ICs | Nets | Pin endpoints | Open digital connections |
|---|---|---:|---:|---:|---:|
| [Six-bit minimum and maximum](../../../../chip-selection/functional-mapping/extrema/packages.svg) | Four four-bit compare digits, five quad selectors, two octal state registers, two publication banks, sample oscillator, reset supervisor and drive-enable FF | 16 | 64 | 226 | 0 |
| [Rounded eight-bit history](../../../../chip-selection/functional-mapping/rounded/packages.svg) | Nine four-bit adder digits across three sums, fixed shifts as wiring, one state bank, one publication bank, sample/enable/reset | 14 | 66 | 190 | 0 |
| [Five-bit saturated tally](../../../../chip-selection/functional-mapping/tally/packages.svg) | Two synchronous count digits, six quad selectors, one state bank, one publication bank, sample/enable/reset | 13 | 27 | 152 | 0 |

All three include one LTC6900, one MCP100T-300I/TT and one SN74LVC1G74. The minimum and maximum use four CD74HC85 and share the selector and storage planner. Twelve equivalent registered lanes are connected to the same six-bit histories. In the rounded history, the ten-bit intermediate is divided by four after addition. Eight history bits suffice by induction. The tally uses the low digit's RCO at the high digit's ENT input. The saturation detector checks only the used bits of the last digit. ENP qualifies the event separately from the terminal count. Clear has priority at the clock edge. Shifting uses the CD74HC194's hold and shift modes with cascaded serial pins. On independent/4 that implementation needs nine ICs, while the residual alternative uses eight.

A synchronous reset edge while POR is asserted and a settled sample after release are proof preconditions. The output buffer is disabled during initialization. The analog oscillator, propagation within a tick, board loading, clock skew, reset recovery and power-up compatibility require separate qualification. The nominal resistor setting is available in each report. A complete numbered digital circuit can still have UNKNOWN setup/hold timing. Hardware verification remains NOT_TESTED.

## Evaluation scope

The fixed C probes are unchanged. Direct recognition remains 24/29, width agreement remains 22/29 and finite trace agreement remains 29/29. Named probes tied to allocated resources increase from 12/29 to 15/29. Whole numbered alternatives increase from ten on five of the twelve inputs to eighteen on eight. Held-out/3, /6 and /8 acquired their first complete boards. Extrema already had two lower-level whole boards. Its previous 11-IC hierarchical plan still covers the two updates only.

Of 44 inputs, nine acquired their first numbered whole board. The new placer returns 34 complete choices on 30 inputs. Of those, 32 use at least one comparator, arithmetic, shift or counter IC; two use a selected state cell and residual register/selector packages. The independent sampled pin oracle checks 86 alternatives, including the previous placements. Parallel ripple-counter wiring has a separate settled-transition oracle. The 44-inventory and its generated HTML, SVG and JSON were replayed offline with an empty executable search path. The initialized whole-graph count remains 38/44, comprising 37 monolithic proofs and one partitioned filter. The fixed twelve retain 10/12.

The fixed filter retains all 51 combinational and two publication obligations. For the additional 24-round, 132-node unmasked word mixer the proof cuts fall at words 55, 111 and 121. Its 13 combinational and two publication obligations pass. The [shared-operand input](../../../../../tests/spec/circuits/reconstruction/shared_difference.dis) reduces a state with a prior 31-bit possible mask to eight bits. Its independent word and publication proof passes. The additional [qualified input](../../../../../tests/spec/circuits/reconstruction/qualified.dis) has a projected event requiring two new logic levels. Its whole sampled graph and numbered package board pass. On the fixed 44 inputs no projected event needed more than one new logic level. Gate depth here counts newly materialized operators above existing word nets. Register-renamed extrema also passes full package induction.

The first two fixed sampled inputs still blocked by package packing are the two-credit inventory (held-out/9, 31 word nets) and the muted warning stretcher (held-out/12, 32 word nets). The residual trial materializes 132 and 95 packages respectively before the 64-package ceiling. This records the observed trial size; a different cut could use fewer packages. For the 4,076-byte filter, the first board-placement check sees 1,378 word nodes, exceeding 256. Its independent partitioned equivalence proof still runs. For each failure the JSON report includes the first unclosed stage and, where applicable, the package count, state root and attempted substitutions.

On I²C, old four-bit state P06 supplies the comparator for `7 < P06`. Two other predicates compare the two-bit registers P13 and P14 with 2. Three CD74HC85 packages provide these signals at their numbered LT outputs. The independent SAT harness supplies every old-state bit, derives its expected expressions from the event IR and detects reversed outputs. The port bindings and remaining work are in the [GPIO expander's partial pin map](event-guards.json). The divider increments its phase word modulo four on its qualified input edge. Its output tests the new phase against two. The existing event relation also retains changes in output enable separately from pin data.

The catalog's carry cascade, counter controls and shift modes use the manufacturers' HC-family function tables. The complete assembly still lacks a qualified 3.3 V delay model for these paths. [TI CD74HC283](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf) · [TI SN74HC163](https://www.ti.com/lit/ds/symlink/sn74hc163.pdf) · [TI CD74HC194](https://www.ti.com/lit/ds/symlink/cd74hc194.pdf) · [TI CD74HC85](https://www.ti.com/lit/ds/symlink/cd74hc85.pdf)

## Reproduction

Run from the project root. Only development verification uses Python, Yosys, the host C compiler and, for the optional independent register-renaming test, a RISC-V assembler. All hardware case names below belong to tests.

```sh
cargo build --release --locked
bio=target/release/bio2rtl
y=$(command -v yosys)
run=build/whole-proof
src=tests/spec/circuits
$bio spec docs/chip-selection/functional-mapping/extrema/program.dis -o build/extrema
python3 "$src/architectures.py" "$bio" "$run" --prove-with "$y"
python3 "$src/partition.py" "$y" "$run/filter"
python3 "$src/reconstruction/whole_boards.py" "$run" docs/research-questions/functional-mapping/reconstruction/evaluation.json build/whole-evaluation.json --prove-boards "$y"
python3 "$src/reconstruction/pin_mutations.py" "$run" "$y" build/board-mutants
python3 "$src/reconstruction/event_pins.py" "$run/i2c" "$y" build/guard-proof
for n in arithmetic qualified shared_difference; do
    "$bio" spec "$src/reconstruction/$n.dis" -o "build/word-$n"
done
python3 "$src/partition.py" "$y" build/word-arithmetic
python3 "$src/prove_architecture.py" "$y" build/word-qualified build/word-shared_difference --functional
python3 tests/spec/production/packages.py "$y" build/word-qualified
```

## Remaining technical questions

| First stage and reproducer | Experiment and remaining question |
|---|---|
| Sample entry in development/5, held-out/2, held-out/4 and independent/7. See the wait paths in each JSON report. | Implicit waits in the recurrence first occur at PCs 0x2c, 0x70, 0x34 and 0x38 respectively. A guard on an old GPIO value may survive several Quantum releases. The retirement graph distinguishes waits, data writes and enable writes. The release-to-retirement liveness bound is UNKNOWN. How can a stuttering refinement relate registered instruction RAM ready/phase to an unbounded functional event trace? Search terms include *fair stuttering simulation*, *latency-insensitive refinement* and *liveness under clock gating*. |
| Divider and I²C in the qualified-event frontend | The divider has three event classes, two edge detectors and four non-hold updates. I²C has seven classes, 21 architectural words, 34 guard predicates and 1,179 non-hold guarded writes. Simultaneous matching writes use old state. The common frontend checked 12 and 3,465 guard/target combinations respectively. The I²C guard comparator pins can be checked independently. Clock sampling, all protocol states, open-drain publication and external ACK timing still need a composed board witness. How can stateful macro-cells share guards across input-event domains with a proof of publication order? Search terms include *multiple-clock sequential technology mapping* and *asynchronous controller decomposition*. |
| Modular correlations in the shared-operand reproducer | Split modular addition/subtraction into at most two arcs, intersect each with known bits, and cancel matching immutable operands. An expression using a different old register does not cancel. Cross-cycle differences between individually unbounded registers need an inductive relation before their storage can be merged. Can modular difference domains provide a compact certificate preserved by independent input events? Search terms include *wrapped intervals*, *modular affine relations* and *bit-vector invariant synthesis*. |
| Word placement of arithmetic under a fixed package budget | The default trial places all available state cuts, tries dropping up to three individually and then tries the residual expression. Every candidate must bind single-driver pins. The DAG budget is 256 visited words, with a depth limit of 96, 384 intermediate signals and 64 final packages. These limits bound the implementation search. A failed trial leaves partial results available. How should live carry/selection boundaries be chosen before package packing to avoid materializing dead wide intermediates? Search terms include *word-level observability*, *multi-output resubstitution* and *bounded technology mapping*. |

The original six source-startup failures remain on their original stimulus. The five wide programs retain L4 UNKNOWN. Retired-event proofs and estimated oscillator rates do not establish pin-cycle or electrical equivalence.

## Reproduction evidence and code

[Regression results](verification.json) include both registered instruction RAM load contracts, each official startup outcome, the four FPGA hashes, the ten TR-1um comparisons and SAT problem sizes. [A reduced counterexample waveform](truncated-carry.vcd) shows the pin-level failure after grounding a connected adder carry. The reproduction script also breaks state clear priority, event qualification, counter cascade, shared comparison and shift mode. Each fault produced a counterexample within ten reset/sample transitions.

The earliest failed stages are retained by [whole::configuration and place](https://github.com/doraneko94/bio2rtl/blob/a678f63ef300551fae577037484df1d8748cf50b/src/spec/hierarchical/whole.rs). Guard factoring uses [realize, small_cut and shannon](https://github.com/doraneko94/bio2rtl/blob/fd5115597e3e1f9511b10c372fa51e0e8173c724/src/spec/factored_events.rs). Range closure uses [modular, cancelled and evaluate](https://github.com/doraneko94/bio2rtl/blob/fd5115597e3e1f9511b10c372fa51e0e8173c724/src/word_updates/interval.rs). The unmasked boundary selection and two separate SAT traversals are in [checkpoints and run](https://github.com/doraneko94/bio2rtl/blob/fd5115597e3e1f9511b10c372fa51e0e8173c724/tests/spec/circuits/partition.py).
