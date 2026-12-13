# Open problems in functional mapping

The following tables preserve the measurements at dc56a2a. The [subsequent reconstruction experiments](reconstruction/README.md) include certified state widths, independent event nets, recursive package placement and a completed partitioned filter proof.

The test oracle observes 29 named signals across 12 fixed programs. A matching finite signal trace can identify a useful net for investigation. Substitution into the circuit requires a proof under the stated input and state domain. The following reduced problems use the original instruction listings. Each input IR contains the backward slice of the named word roots, with the original net IDs. The listings are the frozen programs; the reductions are circuit-level reductions.

| Problem | First obstruction | Downstream effect | Reproducer |
|---|---|---|---|
| Recover an event masked by an endpoint | D. The usable arithmetic enable is a product of history, sample and range. | F. A saturating counter requires an enable independent of its own count. | [Acknowledged tally](guard-factorization/README.md) |
| Prove the width of a rounded feedback signal | C. Bitwise constants lose a relational range bound across an iteration. | F/I. An excessively wide recurrence fails to fit a narrow functional resource. | [Envelope follower](word-invariant/README.md) |
| Keep time in a stateful serial cut | B. Retiring a GPIO read and advancing one Quantum have different schedules. | J/G. A shift equation alone cannot drive the physical clock or determine the publication time. | [Serial receiver](event-boundary/README.md) |
| Allocate word cells sharing a sampled operand | I. The catalog lacks a product-level comparator/feedback macro for the inferred six-bit extrema. | G/H. Mapping must preserve the shared load event, operand fanout and one commit per word. | [Minimum and maximum](stateful-provider/README.md) |
| Scale bit-function construction and word proof | K. The frontend reached 168,191 BDD nodes at word 94. | The preserved word graph then exceeded the 120-second one-step SAT proof budget. | [4,076-byte filter](#nonlinear-filter) |

## Reading the evidence

Run `bio2rtl spec program.dis -o build/repro` from any case directory, then inspect `architecture.functional_netlist`, `architecture.groups` and `allocation.configurations`. The test-only expectations come from [the frozen probes](../../../tests/spec/cover/independent/expected.json). [The row-by-row evaluation](evaluation.json) includes first and downstream causes, full observed matches, search candidates, CLI elapsed time and whole-process peak RSS. These timings include report rendering and depend on the host. Library alternatives can overlap. Only instances with `parameters.selected` enter the logical cover. Product-specific alternatives record the placed roots and their pin bindings independently.

## What was measured

The frozen probe scorer used the same 6,096 inputs per program in both runs. Direct recognitions changed from 13 to 22 of 29, correct function and width from 11 to 19, and assignments to an independently observable physical output from 6 to 9. Both runs matched 29 of 29 when finite composed probes were allowed. These are signal-level scores. The full numbered discrete configurations still cover four of the twelve frozen programs after initialization (eight alternative configurations). They have separate timing and electrical assessments.

In 44 offline CLI runs the matcher proposed 288 cells and selected 85 in 35 programs. The sampled transfer and initialized pad proof passed for 37 inputs, including 32 of the fixed 36 and ten of the frozen twelve. Six inputs have no sampled miter. One exceeded the solver budget. These counts preserve the baseline scope; the new miter additionally substitutes actual functional equations. Single-run median elapsed times for the CLI including report rendering were 33.6 ms before and 36.2 ms after. Parallel proof jobs, process startup and host load affect this measurement. Candidate counts record retained offers after bounded-cut enumeration. They do not count SAT branches or establish optimality.

### Relationship to standard-cell mapping

| Stage | Existing implementation and reuse | Functional mapping boundary |
|---|---|---|
| Frontend and observability | [Word transfer and observable slices](../../../src/word_updates/gpio/cuts.rs), [shared BDD operations](../../../src/word_updates/gpio/functions.rs) and [feedback recognizers](../../../src/spec/groups.rs) supply word and bit semantics. | Bind parameters and state feedback before bit decomposition removes these boundaries. Keep unplaced expressions executable. |
| Boolean technology mapping | [TR-1um mapper](../../../src/cell_mapper.rs) maps Boolean expressions by polarity, shares inversions and reuses generated signals. The [global physical mapper](../../../src/physical_mapping/global.rs) merges component contracts. | The gate library has no sampled update, package inventory or per-product site/pin constraint. A word cell records a register binding, event and output projection. A fixed gate or programmable LUT records actual pins and a truth function. |
| Cover and placement | [Closed-cut cover](../../../src/spec/functional.rs) is shared by the logical view and the new [physical-site allocator](../../../src/spec/logic_sites.rs). Existing [larger product templates](../../../src/spec/cover.rs) and the lower-level [numbered package allocator](../../../src/spec/allocation.rs) remain available. | Candidates consume only closed internal cones, retain boundary fanout and own a root once. Greedy selection is bounded. Shared-output or cross-register macros can still require another representation. |
| Reconnection and proof | [Port-graph construction](../../../src/spec/architecture.rs) and [word and publication checks](../../../tests/spec/circuits/prove_architecture.py) compare substituted equations and residuals against the original transfer. [Physical-site checks](../../../tests/spec/circuits/prove_sites.py) independently interpret numbered pins and LUT settings. | Original BIO startup, analog timing and electrical qualification require separate evidence. |

## Nonlinear filter

**Input and target.** Use the [original instruction listing](filter/program.dis) and [recorded word-miter size](filter/actual.json). The same input is archived at `scale/filter/4096/program.dis` in `docs/baseline/bio2spec-generality-evidence.tar.xz`. Prove all retained next-state bits, reset values, pad data and OE for arbitrary sequences of GPIO words and sample enables. The original 4,076-byte listing is needed to reproduce the size of the proof. A smaller Boolean cone can reproduce a local arithmetic operation but cannot reproduce this solver result.

**Attempt.** The word frontend preserves the observable expression DAG when the 160,000-node bit-function budget is reached. The preceding baseline also timed out at the word-transfer stage for this input. The state miter quantifies forgotten bits separately, tests closure and compares with the original unsliced transfer. The publication miter proves reset and a one-step induction across the whole bank. See the `filter` row in [the measured results](evaluation.json) for the stage reached and resource costs. Check separate stages before using a timeout to infer anything about correctness.

**Research question.** How can the observable word cone be partitioned so that a proved relation over each sub-bank supplies the exact input relation of the downstream publication proof? In particular, how should common arithmetic terms and fanout into multiple retained words be cut without introducing spurious independent inputs? Search terms include *word-level sequential equivalence checking*, *assume-guarantee cutpoints*, *datapath correspondence*, and *partitioned induction*. The existing Boolean technology mapper can generate gates and share expressions. It does not derive inductive word relations or cutpoint contracts.

## Reproduction

The selection CLI needs Rust at build time and runs offline. The following development commands additionally use Python, a C compiler for the independent probe oracle, and Yosys SAT support. Build the baseline executable from commit `608609f6a0987b875333db111333f55c7d1c8025` in a separate checkout and set `BASELINE` to its path.

```sh
cargo build --release --locked
python3 tests/spec/circuits/architectures.py target/release/bio2rtl build/map-replay --baseline-cli "$BASELINE" --prove-with "$(command -v yosys)"
python3 tests/spec/circuits/mapping_evidence.py build/map-replay build/map-evidence
python3 tests/spec/circuits/publish_mapping.py build/map-replay build/map-evidence build/map-examples
python3 tests/spec/circuits/prove_sites.py "$(command -v yosys)" build/map-replay/held-out/{3,5,9,10}
python3 tests/spec/circuits/prove_architecture.py --functional --mutations "$(command -v yosys)" build/map-replay/held-out/11
```


[Regression results](verification.json) cover the Rust suite, each sampled-check status, numbered placements, mutation checks, TR-1um area comparisons, direct cycle replays and ULX3S file digests. The toolchain checks were `cargo fmt --all -- --check`, `cargo clippy --all-features --all-targets --locked -- -D warnings`, `cargo test --all-features --all-targets --locked` and `cargo build --release --locked`. Technology-dependent checks used `make release-regression`, the `compare-mapped` example, `tests/wide/prove.sh`, `tests/timing/{cycle_counter,cycle_divider,variable_pwm}/check.sh` and `tools/reproduce_fpga.sh`. Selection and resource checks used `tests/spec/qualify.sh`, `tests/spec/prove_bom.py`, `tests/spec/prove_packages.py` and `tests/spec/production/packages.py`. The hardware status refers to the mapped targets. Source startup fixtures and wide L4 keep their recorded scopes.
