# Qualified-event controllers and partitioned IC placement

The subsequent study places and proves the complete common-clock divider and expander banks, including their numbered pad drivers. [Clocked boards, timing conditions and proofs](clocked/README.md)

Run `bio2rtl spec program.dis` to get the functional circuit, numbered package assignments, and verification scope in HTML, JSON and SVG. The normal CLI runs offline. The development checks below use Yosys to check the rendered design's source data. [Frozen corpus measurements and per-input results](evaluation.json)

## Event-controlled circuits

| Input | Event classes | State words | Source transitions | Enabled writes before → after grouping | Evidence |
|---|---:|---:|---:|---:|---|
| Clock divider | 3 | 3 | 4 | 4 → 3 | [Diagram](divider4/architecture.svg) · [HTML](divider4/report.html) · [JSON](divider4/report.json) |
| GPIO expander | 7 | 21 | 165 | 1,179 → 63 | [Diagram](i2c/architecture.svg) · [HTML](i2c/report.html) · [Machine-readable controller and pad pins](i2c/report.json) |

The divider detects both transitions on GPIO16 using history H00. Its phase word advances modulo four and its data transfer compares the updated phase to two. The expander has four edge detector equations, including GPIO17 transitions qualified by the level on GPIO16. Five one-bit words receive constant assignments and feed control predicates. P06 supplies a four-bit increment and a comparison, and P07 supplies an eight-bit retained shift. B004 compares the low eight bits of its left-shifted value with hexadecimal 84, the address field corresponding to seven-bit address 42 hex. The controller shares 34 source predicates, 968 Boolean decision nodes and 112 word expressions. Opens of the HTML controller section expose every enable, data index and hold default. Protocol names such as address acceptance or ACK generation still require an external transaction contract before they can be claimed as independently recognized functions.

All writes in a qualified step read old state and commit together. The SAT harness independently instantiates the original transfers, class guards, history updates and all bits of each register. It compares them with the shared datapath for arbitrary bank values, input and history. A separate base and step proof discharges each pad bit claimed constant. GPIO17 has data permanently zero and a writable enable. A DBV SN74LVC1G04 drives pin 2 of a DBV SN74LVC1G07. Pin 4 of the latter connects to SDA and can only pull it low or release it. The input on GPIO16 remains independent. Supply, pull-up, loading and timing must be evaluated on the target board. GPIO18 and GPIO19 use independently controlled three-state drivers. The event-level expander has proved pad and guard subcircuits; the state bank and event scheduler do not yet have a complete numbered board placement.

An additional [two-edge response](../../../../../../tests/spec/circuits/reconstruction/edge_response.S) changes its state encoding between 2 and 5. An additional sampled [bidirectional circuit](../../../../../../tests/spec/circuits/reconstruction/sampled_bus.S) places and proves eleven ICs, including open-drain and three-state outputs. The [published example](sampled-bus/report.html) includes their numbered connections.

A [second sampled circuit](../../../../../../tests/spec/circuits/reconstruction/address_outputs.S) exercises eight independent decode outputs from two pairs of address inputs. One SN74LVC139A supplies both active-low banks in the ten-package board. Its PW pins 2/3 receive GPIO0/1 and pins 14/13 receive GPIO2/3. Swapping the first pair produces a [counterexample](address-outputs/address-fault.vcd). The [normal CLI diagram](address-outputs/architecture.svg) also shows the shared output bank. A three-input XOR with its C input strapped high is available as an XNOR truth-table site. [TI decoder pin table](https://www.ti.com/lit/ds/symlink/sn74lvc139a.pdf) · [TI XOR pin table](https://www.ti.com/lit/ds/symlink/sn74lvc1g386.pdf)

## Sampled board placement

| Input and implementation | Previous ICs | Current ICs | Nets | Used / spare gate or MUX channels, previous → current | Combinational package levels, previous → current |
|---|---:|---:|---:|---|---|
| Falling saturating counter using two SN74HC163 | 13 | 10 | 27 | 6 / 18 → 6 / 8 | 3 → 3 |
| Same counter using arithmetic and comparators | 15 | 12 | 40 | 9 / 15 → 9 / 5 | 7 → 7 |
| Six-bit extrema | 16 | 16 | 64 | 15 / 5 → 15 / 5 | 4 → 4 |
| Rounded weighted sum | 14 | 14 | 66 | 0 / 0 → 0 / 0 | 5 → 5 |
| [Two-credit controller](held-out-9/architecture.svg) | incomplete, 132 in residual trial | 82 | 352 | 100 / 204 → 100 / 6 | 45 → 45 |
| [Muted warning stretcher](held-out-12/architecture.svg) | incomplete, 95 in residual trial | 67 | 273 | 102 / 114 → 102 / 4 | 44 → 44 |
| [4,076-byte filter](filter/architecture.svg) | stopped at word-count guard | 1,535 | 6,647 | unavailable → 5,040 / 0 | unavailable → 577 |

A fourth newly completed input, independent/6, closes with 76 packages, 322 nets and 2 placement regions. Its two retained words also carry a separately proved offset of −1 modulo 2³². Their physical storage stays independent.

A channel counts an independent gate or one MUX lane. Comparators, adders, registers and oscillators count as packages separately. Levels count combinational packages between clocked boundaries. The two previous incomplete trials were profiled with the old MUX mapping and its package cap lifted for measurement. The previous CLI never accepted them. Electrical delay closure is open for the newly completed digital designs.

The extractor builds a topological worklist from each live D input. Each region has at most 32 word operations. Regions retain state ownership and share physical bus names across fanout. The placement budget counts allocated bit nets plus four units per materialized word. A failed region records candidate pin assignments and unclosed boundaries. The placer compares residual MUX packing with two-input truth-table cuts on independent gate sites. It also tries replacing individual state cells and orders feasible trials by package count, connected pins, structural depth and spare gate channels. Timing is checked separately where catalog bounds exist. The search does not prove minimum package count.

The large filter has 44 regions. The numbered-pin verifier proves word-width equalities against the extracted reference, then uses proved boundary bits in downstream obligations. At words 624, 1008 and 1296, making bits independent admits spurious inputs. Restoring the physical cones closes all three obligations. The last comparison verifies the D inputs of every register owner and alias, reset initialization and settled previous-state publication. Grounding a connected carry produces a concrete counterexample with the real upstream connections. Grounding the independently tested boundary from word 42 bit 0 in region 0 to the adder for word 49 in region 1 also fails. [Inter-region input waveform](boundary-input.vcd) The separate 53-obligation transfer proof establishes the initialized source-to-functional relation.

## Reproduction

Run these commands from the repository root. The unit and cohort suites keep the existing inputs and scorers.

```sh
cargo test --all-features --all-targets --locked
cargo build --release --locked
bio=target/release/bio2rtl
y=$(command -v yosys)
run=build/event-placement
tests=tests/spec/circuits
python3 "$tests/architectures.py" "$bio" "$run" --prove-with "$y"
python3 "$tests/partition.py" "$y" "$run/filter"
python3 "$tests/reconstruction/check_boards.py" "$run" "$y"
for case in divider4 i2c; do
    python3 "$tests/reconstruction/event_datapath.py" "$run/$case" "$y"
done
for fault in old-state missing-condition event-order active-high inverted-enable; do
    python3 "$tests/reconstruction/event_datapath.py" "$run/i2c" "$y" --fault "$fault"
done
for name in edge_response sampled_bus modular_pair address_outputs; do
    "$bio" spec "$tests/reconstruction/$name.dis" -o "$run-extra/$name"
done
python3 "$tests/reconstruction/event_datapath.py" "$run-extra/edge_response" "$y"
python3 tests/spec/production/packages.py "$y" "$run-extra/sampled_bus" "$run-extra/address_outputs"
python3 "$tests/reconstruction/decoder_fault.py" "$run-extra/address_outputs" "$y"
python3 "$tests/reconstruction/prove_relations.py" "$y" "$run-extra/modular_pair"
python3 "$tests/reconstruction/event_placement_results.py" "$run" build/event-evidence
```

## Open problems and reproducible boundaries

| First open obligation | Observation and next technical question |
|---|---|
| Retirement-to-event progress, four implicit-wait inputs | The first recurrence waits are development/5 at 0x2c, held-out/2 at 0x70, held-out/4 at 0x34 and independent/7 at 0x38. A retired-read transition with a pending wait has no proved upper bound on Quantum releases. The reports expose write sites and successors. Which fairness conditions on instruction-ready and release phase give a sound stuttering simulation? [Existing wait reproducer](../../../event-boundary/README.md) |
| `fsmd::extract` to numbered state bank, I²C | The source checks 3,465 guard/target combinations. The expander's 63 grouped transfers share predicates across seven event classes. Proving the digital step and individual pad circuits does not supply the physical latch point for simultaneous detector events, ACK setup or bus arbitration. How can a multi-event controller be partitioned into a common sampled state bank and hazard-safe boundary capture? [Controller and actual equations](i2c/report.json) |
| `region_pins.verify` under cut abstraction | Independent cut bits permit an infeasible assignment at a shared fanout. Reconnecting all physical cones discharges the spurious witness. A grounded carry still fails after reconnecting. Which SAT-derived relations would restore only the correlated inputs? Search terms include *cutpoint refinement*, *assume-guarantee reasoning* and *reconvergent fanout*. [Actual wiring-fault trace](cross-region-carry.vcd) |
| Timing of wide physical placement | The filter has 577 combinational package levels, including cascaded carries. There is no complete min/max timing, fanout, load or clock-distribution model for the assembly. Physical frequency, PCB feasibility and startup are unknown. Separate-direction gate delays and board loads are required before comparing timing slack between alternative placements. Which proved state-preserving cuts admit retiming under previous-value publication constraints? [Source placement and pin closure](https://github.com/doraneko94/bio2rtl/blob/4517512dd30c46b2a9c3bcc00504ac15e0161176/src/spec/hierarchical/whole.rs) |
| Modular state differences | The common analyser proves an exact constant offset modulo 2³² when the normalized next terms close under the proposed relation. An independent addend breaks the certificate. The additional BIO proves a distance of one on the original unsliced state. Nonconstant difference intervals, cross-event closure and state-bank elimination remain open. [Minimal source](../../../../../../tests/spec/circuits/reconstruction/modular_pair.S) |

Known source-startup mismatches retain their original six failing stimuli. The five wide programs retain L4 UNKNOWN. Target hardware remains NOT_TESTED. [Regression evidence](verification.json)
