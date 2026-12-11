# Common-clock implementation of qualified BIO events

| Input | Numbered packages | Nets | Variable state Q lanes | Longest combinational path in package levels |
|---|---:|---:|---:|---:|
| [Divider](divider4/architecture.svg) | 15 | 41 | 4 | 9 |
| [Bidirectional GPIO expander](i2c/architecture.svg) | 368 | 1,381 | 49 | 32 |
| [Nonlinear filter](filter/architecture.svg), original | 1,535 | 6,647 | 8 | 577 |
| Nonlinear filter, conditional-add alternative | 1,067 | 5,207 | 8 | 665 |
| [Weighted counter](held-out-9/architecture.svg), original / alternative | 82 / 82 | 352 / 352 | 32 | 45 / 26 |
| [Pulse generator](held-out-12/architecture.svg), original / alternative | 67 / 67 | 273 / 273 | 34 | 44 / 25 |

The resource counts include the sample oscillator and reset IC. The Q column counts distinct variable state nets driven by numbered register outputs. A level counts a combinational package on a structural path. A four-bit adder contributes one level. Physical delay depends on the arcs traversed, their loads, the clock tree and PCB wiring. The reports include the device timing fields available in the catalog. [Divider report](divider4/report.html) · [Divider JSON](divider4/report.json) · [Expander report](i2c/report.html) · [Expander JSON](i2c/report.json)

## Input and publication contract

The compiler lowers the machine-derived event relation to the shared word graph. Each detector reads the resolved GPIO level and registered history. The class decoder and shared predicate decisions enable the D inputs of the state bank. All updates read old Q and commit on the same rising sample edge. Reset maps each logical seed to physical zero using XOR. Fixed-bit closure removes constant lanes. Data and output enable have independent registered values. An open-drain SDA driver releases the bus when disabled. The proof includes the register outputs, retained aliases, implicit constant bits, pad enables and data on every driven pad.

The divider has three event classes and three source state words. The numbered circuit was checked against a separate translation of the reference assembly's rise-count, low-two-bit phase and output decision. The expander has seven classes and 63 enabled transfers into 21 source state words. Twelve CD74HC85 comparators and ten CD74HC283 adders implement its comparisons and arithmetic. Of its 368 packages, 311 are SN74LV157A multiplexers. The expander passes the existing independent resolved-bus bench at 100 and 400 kHz SCL, sweeping 40 offsets at each bus rate. The test observes ACK, NACK, repeated START, the ID register, data reads, GPIO direction and release. The two runs use ideal 5 MHz and 25 MHz sample clocks. Their zero-delay logic simulation establishes finite protocol behavior.

The installed resistor setting gives a nominal 100 ksample/s oscillator, or 10 µs between samples. An arbitrary-phase input must hold each required level longer than one local sample interval plus setup and hold to guarantee observation. Ordered transitions need distinct observations when their order changes the source result. The 100 ksample/s setting cannot guarantee capture of 100 or 400 kHz SCL. With reset held for three sample periods and an ideal 100 ksample/s clock, the first 100 kHz profile reaches a rising SCL edge at 178.801 µs where SDA is high and OE is off while the receiver expects an actively driven low ACK. The 5 MHz and 25 MHz tests sweep 40 offsets spanning their respective sample periods. The generated network has no input synchronizer. Its maximum physical sample rate and source instruction latency are unknown. The source and destination must start in corresponding activated states and observe the same sequence of pin levels. Neither a missed short pulse nor an arbitrary change during BIO polling is covered.

## Recognition and physical ownership

The fixed oracle still uses the original C probes, machine listings and input sequences. Direct recognition changed from 24 to 29 of 29, width agreement from 22 to 28 and explicit physical ownership from 15 to 16. All 29 finite probes agree. Newly labeled functions include a retired-read rising edge, a modulo counter, a priority up/down state, a rounded accumulator and a weighted tally. Full-width ROBDD induction checks the seed and next-state bound for the modulo counter (11), slew and credit (255), and reload countdown (7). An independent SAT check uses the original uncut transfer. The four-sample contact-history probe includes the current data bit. The feedback register retains three previous bits. Its width remains a mismatch in the fixed scorer. [Per-unit results, bindings and ownership](comparison.json)

| Fixed unit | Previous obstacle | Evidence from the present run |
|---|---|---|
| 2, rising edge | Partial matching at a retired GPIO boundary | The original and complemented bit functions are tested against old/current input; a later implicit wait keeps release timing open. |
| 2, modulo twelve | Algebraic form of the comparison and missing state bound | An enabled modular increment with equality expressed as unsigned less-than-one matches the library transfer. The initialized upper bound is 11. |
| 3, slew | Priority and decrement encoded by a Boolean-valued operand | A priority up/down transfer checks that the decrement is Boolean. The upper bound of 255 gives eight bits. |
| 8, rounded history | Rounding bias and word add tree absent from the function library | A parameterized match checks the half-unit bias before the shift. Moving it after the shift yields a counterexample. |
| 9, credit tally | Guarded fixed-weight sum and state width | The transfer and initialized bound justify an eight-bit weighted counter. Its physical assignment now meets the unchanged scorer. |
| 12, retrigger count | The generic word bound exceeded the state actually reachable from reset | The all-input next-state induction establishes the upper bound of seven and recovers the three-bit requirement. |
| 4, contact history | The functional boundary includes both the state prefix and live input | Three stored bits plus the current pin provide four samples; the scorer still records a width mismatch. |

Thirteen probe units have no separately attributed physical assignment. For held-out 2 and 4 the retired-read recurrence crosses an implicit wait. A rising edge, left shift, modulo count, contact history and persistent-high predicate have no proved fixed-period schedule there. For held-out 1, 3, 6, 7, 8 and 12 the missing owners concern the larger comparison, both direction comparisons and slew state, load command, high window, rounded history and active predicate. Their computations can participate in a whole digital board while the mapper lacks a separately identified provider for the probe root. Attributing every cone to its enclosing board would change the scoring criterion. The complete case and proof tables include both the partial functional assignments and each numbered alternative. [44-input evaluation](evaluation.json)

For a certified fixed difference, the mapper can retain one register and reconstruct the observed low prefix of the other with a modular addition. It requires a full prefix of actual retained owner bits, the correct reset relation and a single sampled transfer. On the existing modular pair the upper bits of the broader word cannot be inferred from the narrower one. The reverse orientation removes four Q lanes. The resulting 14-IC board passes both the unsliced relation proof and induction through the physical pins. Changing the restoration offset by one produces a counterexample. Suppressing register writes on concurrent detector outputs also produces a counterexample on the expander. The solver inputs are preserved in the verification summary. A separate three-bit accumulator advances by three on rises and publishes a selected bit on falls. Its 15-IC board passed the pin proof. [Modular-pair input](../../../../../../../tests/spec/circuits/reconstruction/modular_pair.S) · [Additional edge program](../../../../../../../tests/spec/circuits/reconstruction/edge_toggle_mask.S) · [Restored-state circuit](modular_pair/architecture.svg) · [Additional edge circuit](edge_toggle_mask/architecture.svg)

## Remaining engineering questions

| First open stage | Reproduction and measured outcome | Question for further work |
|---|---|---|
| Core retirement and reaching the next GPIO read after an implicit Quantum wait | At Q=256 four images make one read over 512 releases. Each shows 507 instances of ready=0 and dead_cycle=1 at its stationary fetch. At Q=255 and 257 the observed read counts are positive and differ by program. With a continuously valid local fetch, the registered RAM toggles dead_cycle every ACLK. Even spacing preserves the non-accepting phase. Odd spacing reaches a ready release within two opportunities. Extracting the three RHS expressions from the reference RTL proves that recurrence for either initial phase and arbitrary quanta_halt. The experiment does not prove that the core enters and stays in that request forever. | Can a reachable invariant connect the pipeline's held request address, core enable and reset/load history to the conditional RAM SCC? Search terms include *liveness-to-safety*, *stuttering refinement*, *clock-enable reachability*. [Wait evidence](reachability.json) · [RAM-to-release miter](../../../../../../../tests/spec/circuits/reconstruction/wait_handshake.py) |
| Conditional-add chain in the filter | A typical stage computes a conditional modular increment, mixes the result with a shifted copy and masks it. The next comparison reads that result. Factoring the increment saves 468 packages. Its longest path contains 235 adder levels, 142 MUX, 142 inverter and 146 XOR levels. The baseline critical path contains 289 adder, 144 AND and 144 XOR levels. Moving rounding through a shift produces a counterexample. The original filter still times out in the monolithic SAT run. Both numbered boards pass by partition. | Which word cuts permit carry-select or local truth-table replacement while preserving all fanout and the unregistered read-to-publish latency? Search terms include *arrival-time driven mapping*, *conditional-sum adders*, *reconvergent cut resynthesis*. [Filter graph](filter/architecture.svg) · [Word placer](../../../../../../../src/spec/hierarchical/whole.rs) |
| Clock-to-pad and register timing across the board | The board timer has no complete 3.3 V min/max delay set for the arithmetic, gate, buffer and resolved open-drain paths. The first uncovered arc is the three-state buffer for the divider and open-drain buffer for the expander. A data/enable counterexample exists when OE is inverted. External pull-up rise time and setup/hold at the receiving device remain open. | Which load, pull-up, skew and delay envelopes bound both data and enable through a bidirectional pad for a chosen SCL waveform? [Expander numbered wiring](i2c/report.json) |
| Observable shift-state boundary | Three retained Q bits plus the current sampled pin determine the four-bit contact-history probe. Counting four physical Q bits would introduce storage that the original output cone does not require. | How should a stateful cell expose a bypass input in addition to its owned Q lanes while preserving the fixed scorer and old/new observation times? [Unit results](comparison.json) |

## Regression scope

The fixed twelve have initialized sample proofs on 10 inputs and 24 numbered alternatives on 10 inputs. Across 44 machine images there are 37 monolithic sample proofs and one filter result discharged by 51 word obligations and two publication obligations. The divider and expander have separate qualified-event pin proofs. Four implicit-wait inputs still lack a proved bound on reaching the next GPIO read. All 91 previously checked numbered configurations retained identical wiring. The new total is 101 sampled and two event configurations. The two additional inputs above are outside these denominators.

The TR-1um replay retained all ten cell/area comparisons. The five wide programs retained all 25 area comparisons and passed their initialized pin-transaction contracts. Wide L4 is UNKNOWN. The cycle-level divider regression explored 1,977,825 official-model states, and its independent bridge replay compared 68,256 half cycles over twelve sequences. The two counter synchronizer configurations passed the same cycle regression. These checks apply to the bio2rtl cycle circuits. Both ULX3S builds reproduced the previous RTL and bitstreams. The original startup replay yielded 30 passes and six failures. No target hardware measurement was performed.

## Reproduction

Use the normal Rust CLI to obtain the HTML, JSON and SVG. An empty tool PATH is used in the cohort replay. Python, Yosys and the Verilog simulator below are developer verification tools.

```sh
cargo build --release --locked
bio=target/release/bio2rtl
y=$(command -v yosys)
r=build/qualified-events
t=tests/spec/circuits
s=$t/reconstruction
"$bio" spec examples/clock_divider_by4/clock_divider_by4.dis -o "$r/divider4"
python3 "$t/architectures.py" "$bio" "$r" --prove-with "$y"
python3 "$t/partition.py" "$y" "$r/filter"
python3 "$s/check_boards.py" "$r" "$y"
for n in divider4 i2c; do python3 "$s/event_datapath.py" "$r/$n" "$y"; done
python3 "$s/clocked_pins.py" "$r/divider4" "$y" --divider-reference
python3 "$s/event_datapath.py" "$r/i2c" "$y" --fault simultaneous
for fault in publication event-loss; do python3 "$s/clocked_pins.py" "$r/i2c" "$y" --fault "$fault"; done
for half in 20 100; do python3 "$s/transaction_board.py" "$r/i2c" --sample-half-period-ns "$half"; done
# Expected counterexample at the installed nominal sampling rate, with a clocked reset.
if python3 "$s/transaction_board.py" "$r/i2c" --rated-only --sample-half-period-ns 5000; then exit 1; fi
grep -F 'SDA/OE at rising edge' "$r/i2c/bus-bench-5000ns-rated.log"
python3 "$s/state_certificates.py" "$y" "$r"/held-out/{2,3,8,9,12}
for n in modular_pair edge_toggle_mask; do "$bio" spec "$s/$n.dis" -o "$r-extra/$n"; done
python3 "$s/prove_relations.py" "$y" "$r-extra/modular_pair"
python3 tests/spec/production/packages.py "$y" "$r-extra/modular_pair"
python3 "$s/state_certificates.py" "$y" "$r-extra/modular_pair"
python3 "$s/clocked_pins.py" "$r-extra/edge_toggle_mask" "$y"
python3 "$s/wait_handshake.py" "$BIO_RTL/rtl/bio_bdma.sv" "$r-wait" "$y"
python3 "$s/event_placement_results.py" "$r" "$r-public" --baseline-run "$BASELINE_REPORTS"
```

Set `BIO_RTL` to the reference RTL checkout and `BASELINE_REPORTS` to the cohort generated with revision `86888b9`. The checked-in wait observations use the original reference image, load and stimulus. For a fresh startup replay, the preparation commands are in the preceding reconstruction study. [Verification results](verification.json) · [Previous study](../README.md)
