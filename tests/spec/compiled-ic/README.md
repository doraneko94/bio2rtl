# Discrete IC selection from alternative C implementations

This cohort tests the path from editable C through the official BIO compiler and the normal offline `bio2rtl spec` command. The baseline is `2b78b0a2f4a4c25d26adb522b6ac0accf2c7a42e`. The first development input reproduces the previously reported counterexample verbatim, including its relocated pins.

## Contracts and scoring

Each row in `cases.tsv` defines a separate executable. Parallel or independently latched serial operands feed a modulo accumulator with a held carry (PDM) or a saturating total. The mailbox has independent receive, commit and transmit banks. Serial reception is MSB first. A rising tick consumes the old setting. Latching samples the old receive bank. Active-low clear affects the accumulator and output only. The mailbox instead uses level-sensitive active-low parallel load before a transmit shift. Logical comparisons start at the initialized Quantum loop. Physical tests separate clock edges, guarantee data setup, reset arithmetic storage, and train the serial banks before observing the pins. The physical 3.3 V deadline and hardware are unqualified.

The matrix crosses five function/source combinations with data widths, three GPIO layouts, wide addition, wrapped-result comparisons in both operand orders, a headroom test, split-limb addition and a Boolean carry-prefix implementation. It includes non-nibble widths. Negative cases change a reachable output through false carry on equality, a sticky flag, a lowered ceiling, a transparent serial setting or transmit overwrite. Two capacity controls require retention of the recognized function but no complete design from the current binder (more than one receive package, or more than nine packages).

Freeze this matrix before changing recognition. Evaluate development programs on the baseline first. Run holdout programs for the first time only after freezing the analyzer, comparing both CLIs on identical machine images. Count every row, including compiler failures and timeouts. Report complete candidate recall, false whole designs, boundary refusals and proof results separately by cohort. No chip names, C macros, fixture schemas or oracle descriptions enter the analyzer. The separate evidence for this population applies to these transfer families and build settings.

## Reproduce

To run the selection regression without installing bio-sim, an HDL simulator or a C compiler, replay the exact published listings. This checks the recovered machine bytes, functional port assignments and complete parts list. Each directory below `build/ic-replay` contains the normal HTML, JSON and SVG report.

```sh
cargo build --release --locked --bin bio2rtl
python tests/spec/compiled-ic/replay.py target/release/bio2rtl build/ic-replay
```

From the bio2rtl root, build the official simulator at the revision in the [C build guide](../../../examples/BIO_SIM_SOURCES.md). Use Zig 0.16.0, GNU RISC-V binutils, Icarus Verilog, Yosys and Berkeley ABC. The pin-equivalence workflow specifies the Yosys version used for the published proof. These tools are development dependencies.

```sh
cargo build --locked --release --bin bio2rtl
BIO_SIM="$PWD/build/practical-bio-sim"
python tests/spec/compiled-ic/evaluate.py "$BIO_SIM" target/release/bio2rtl build/ic-cohort
python tests/spec/compiled-ic/pin_mutations.py build/ic-cohort build/ic-pin-faults
python tests/spec/compiled-ic/upstream.py "$BIO_SIM" target/release/bio2rtl build/ic-official
```

Each output directory must be new. The first command-line driver archives the pinned compiler sources into the output directory, builds each C program with the official post-link errata check and verifies that every instruction byte in the listing matches the linked binary. Under each image ID, open `spec/report.html` or use `spec/report.json` to inspect the actual selected packages and their numbered pins. `proof.log` contains the sequential ABC proof. The oracle derives its results from the sampled public interface, uses unrestricted input for the proof, and includes reset and simultaneous transitions. The independent physical models are in `examples/performance/parts.v`. They are wired from the pins returned by the selector.

The first 36 source configurations are in `cases.tsv`. The eight remaining-distance implementations in `confirmation.tsv` were created after the second analyzer freeze. The last ten in `independent.tsv` were created after the third freeze. They add a carry calculation using the two high operand bits and the high sum bit, a fourth GPIO permutation, and previously unused width and implementation combinations. Each phase has a separate first-run score. The first suite includes two source settings that compile to identical bytes. The published scorecard gives their hashes so that they can also be counted once.

To compare a baseline executable against the **same** machine images, use:
```sh
python tests/spec/compiled-ic/evaluate.py "$BIO_SIM" /path/to/baseline/bio2rtl build/ic-before --images build/ic-cohort/sw --observe
```

`--observe` records selection results without running pin simulation or formal proof. The default mode requires every expected circuit, rejects all mutations, exercises the official APB model and checks the generated sample core. The physical sweep covers every reachable old value and operand through 8 bits. Wider arithmetic tests cover every operand at zero and all low-bit carry boundaries. Mailbox tests transfer every word while replacing the committed bank during transmission. The scorer checks the exact source and destination pins in logical bit order, the clock and reset roles, and the operand width against the external interface. Both capacity controls require the correct functional transfer with zero complete implementations. `upstream.py` independently compiles every unmodified `sw/*/main.c` shipped by the pinned simulator and records separate results for the official listing and numeric disassembly of the linked bytes.

The [evaluation report](../../../docs/compiled-ic/README.md) includes the limitations and the results of the first runs. The [machine-readable scores](../../../docs/compiled-ic/results.json) include exact BOMs, image hashes, counts and counterexamples.

To repeat the official GPIO waveform check with digital state recurrence, build the pinned bridge and pass it to the stock example runner. It compares every observed DATA/OE transition with the measured widths through a repeated projected state after APB start.

```sh
bash tools/bio_reference/build_state_bridge.sh "$BIO_SIM" build/ic-bridge
python tests/spec/compiled-ic/upstream.py "$BIO_SIM" target/release/bio2rtl build/ic-stock-checked --state-bridge build/ic-bridge/bio-state-bridge
```

The two formerly missed reports can also be generated offline from the [compiler-produced fixtures](../../fixtures/stock-bio/).

For the existing C circuits and alternate optimization levels, set `ZIG` to your Zig executable and run:
```sh
python tests/spec/generality/evaluate.py target/release/bio2rtl build/ic-optimization/practical
python tests/spec/generality/optimization.py target/release/bio2rtl build/ic-optimization
```

To regenerate the historical scorecard, use `evaluate.py --group GROUP` with separate output directories for each analyzer. `evidence.py ROOT OUTPUT` reads `base-GROUP`, `complete-GROUP`, the first results in `first-development`, `first-holdout`, `first-boundary`, `confirmation` and `independent`, as well as `external-before`, `qualified-external`, `pin-negatives-verified` and `architecture-cross`. Save first-run console output as `ROOT/first-holdout.log` for rejected input diagnostics. The scorecard checks image identity across runs and requires the successful ABC proof log for every final positive.

### FPGA and TR-1um qualification

With the tools above on PATH, the following independent check needs only the
archived C listings and the installed compiler. It emits synthesizable
`core.sv`, runs actual ECP5 family synthesis and checks the generated physical
TR-1um netlist against the mapping proof. For each functional mutation the
unchanged independent oracle must produce a reachable counterexample.

```sh
python tests/spec/compiled-ic/backends.py target/release/bio2rtl build/ic-backends --compiled-only --jobs 4
```

To include the fixed 44 reports, the stock compiler examples and the six C
demos, pass the fixed corpus directory (containing `input/` and `summary.json`),
the previously built stock `sw/` tree and the directory of C demo compiler
outputs, in that order. `--optimization-dir` takes the directory containing
the `practical/` and `optimizations/` suites produced by the generality tests.
Use `--observe` when testing an older CLI to record its refusals. The explicit
clocked contracts and startup proofs for blink and invert are a separate run.

```sh
python tests/spec/compiled-ic/backends.py target/release/bio2rtl build/backend-all "$FIXED_44" "$STOCK_SW" "$C_DEMOS" --optimization-dir "$C_OPT" --jobs 4
python tests/timing/portable_gpio/check.py target/release/bio2rtl build/clocked-gpio --invert "$STOCK_SW/invert/invert.dis"
```

See the [backend results](../../../docs/compiled-ic/backends.md) for the clock
assumptions, cross-checks and remaining unsupported cases.
