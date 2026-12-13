# Selecting chips from sampled BIO circuits

The word frontend can certify narrower feedback storage with a simultaneous interval closure. The mapper can regenerate a count-independent event, expand state cells into physical providers and expose multiple old-Q outputs. Develop a new expansion in `technology/deployment/functional_cells.json`, with numbered pin and supply semantics in `devices.json`. Reuse the port interpreter when checking the actual product. The [reconstruction guide](research-questions/functional-mapping/reconstruction/README.md) covers the shared interval transfer, event projection, pin ownership, partitioned proof and counterexample commands.

Run `bio2rtl spec program.dis -o build/selection`. Open `report.html` for the implementation choices or use `report.json` for net IDs and all assignments. A linked numeric listing is sufficient. Host clock and aperture can be unknown. A circuit here means a part of the sampled computation. Its width or operator count can differ from the number of flip-flops, ALUs, packages or CPU instructions in an implementation.

## What the compiler extracts

The sample boundary uses the normalized word transfer from bio2rtl. Demand starts at pad data **and** output enable and propagates back through feedback until stable. Each shared expression gets one ID. A register records its old value, D net, initial word, retained bits, ordered write predicates and any priority clear. A clear discovered in a sampled expression is synchronous to its update. Edges in the decision diagram describe transitions between synchronized samples. They carry no absolute pin frequency. All registers read the previous bank and commit together. Sampled pad publication has a further boundary. The generated `sampled-circuits.sv` exposes `restart`, `sample_enable`, pad data and direction.

The graph exposes word ALUs, comparators, logic, muxes and shifts even if the program has no recognized peripheral name. Feedback annotations currently cover low-bit wrapping counters, some left-serial recurrences and bounded reload with saturating decrement. Remaining nodes stay in the transfer. The number of previous-state bits retained for a shift can be smaller than the width of the new word. A register with a 32-bit machine invariant can have a separate, smaller inductive reload bound.

The RP backend can replace an observable net or a register bank with a peripheral call. Roots supplied by the peripheral cease to be evaluated by C. Other consumers of the same net keep it live. SIO INTERP0 extracts unsigned fields. A PIO worker can hold, wrap or reload and count. Workers can share a program within a block. Two FIFO writes and one FIFO read per operation are charged to the CPU. An autonomous parallel capture requires a stronger check on *every* driven output bit, its enable, its source pin and the initialized edge history. This uses a PWM sample strobe and samples all data and trigger bits with one PIO instruction. Alternate covers are separate configurations in the report.

## Measured selection results

The development branch started at `49e563d`. The compiler was frozen at `9df8dca`, followed by the independent C references, compiler options, expected functions and machine-image hashes at `2b71524`. Only the listings entered the recognizer. The following table uses the same twelve development images and the same separate twelve independent images for both compiler versions. All use one BIO core. The component audit associates emitted ports with independent equations and checks them with SAT. A compound function that the reviewer had to reconstruct is outside the direct recognition numerator. [Frozen evaluation contract](../tests/spec/circuits/independent/SCORING.md) · [Per-program data and placements](baseline/bio2spec-circuits.json)

| Measure | Previous twelve, now development | New independent twelve |
|---|---:|---:|
| Expected units present as identifiable blocks with verified parameters and connections | 23/28 | 20/32 |
| Further units established by reviewer composition | 3/28 | 9/32 |
| Units without a recovered circuit | 2/28 | 3/32 |
| Images with all expected unit counts and attributed specifications | 8/12 | 3/12 |
| Emitted combinational operators individually checked on their retained bits | 142/142 | 153/153 |
| Reconnected observable state/pad step, arbitrary inputs and state satisfying the invariant | 11/12 | 11/12 |
| Full mapping requiring only PIO and a dedicated peripheral after startup | 1/12 | 1/12 |
| Concrete CPU + peripheral placements tested with assembled workers / field model | 8/12 | 7/12 |
| All-CPU initialized reference replay | 11/12 | 11/12 |
| Official BIO digital pad trace from host start, 512 samples | 11/12 | 9/12 |
| Complete production speed / electrical qualification | 0/12 | 0/12 |

The archived high-level-label scorer still gets 7/28 on the development inputs on both versions. The original score used the high-level `features` field. The new block audit also reads typed `circuits`. These are separate metrics. On the new set the earlier compiler published a four-contact threshold truth table and four Boolean taps for the Gray decoder. It produced all-CPU updates for 11 programs and no complete autonomous hardware proposal. The new 62.5% direct recall falls short of the 80% target. A CPU-free initialized implementation exists for 8.3%, below 70%. Including all-CPU implementations yields 91.7% at the sample boundary, with service deadlines open.

On the new set, the three specialized internal feedback labels comprise two wrapping counters consistent with the original purpose (images 8 and 11) and one behavior-equivalent countdown interpretation of a one-bit latch (image 9). This is two unambiguous purpose labels out of three; 153/153 refers specifically to checked combinational values. The direct-unit count uses the frozen expected set. It does not measure false positives among every possible higher-level interpretation.

For the new cohort, three of the 32 expected units have a demonstrated entire PIO implementation (the falling detector, its parallel bank, and the six-bit phase counter). Other configurations offload suboperations or register storage. Seven applications admit at least one such mixed partition. Unspecialized FPGA logic was synthesized and routed out of context for all 11 available sampled cores. This establishes map and internal timing evidence. Board wiring and the sample clock remain separate jobs. No application received a qualified product or board PASS. The digital operator check covers data on the retained bits; semantic naming has an ambiguity in the transition-alarm case below.

### Formerly held out

The first numeric column counts units identified by the archived high-level features; the second counts directly exposed units after the change. The per-unit audit also records equations and uncredited compositions.

| Program | Earlier | Circuits | Observed result and remaining limitation |
|---|---:|---:|---|
| Three-contact voter | 1/1 | 1/1 | Complete truth table; field extraction can use INTERP. |
| Parallel capture | 0/2 | 2/2 | Rising GPIO0, eight bits on GPIO2–9, retained byte on GPIO12–19. PWM0A + one SM runs autonomously. |
| Consecutive-high qualifier | 0/2 | 1/2 | Four-bit shifted word, three old bits. The all-high reduction requires following the arithmetic and comparator. |
| Programmable slot | 2/2 | 2/2 | Four-bit wrap and live equality. One PIO worker can advance the phase. |
| Three high samples in twelve | 0/2 | 0/2 | Explicit wait at 0x20 and implicit wait at 0x2c both lie on each retired read-to-read path. |
| Retriggerable pulse | 0/3 | 3/3 | Rising trigger reloads bits 1–5; hold-at-zero countdown and nonzero comparison. PIO implements reload/decrement. |
| Interlocked PWM | 0/3 | 3/3 | Five-bit wrapping phase, live comparator and two-contact interlock. PIO handles phase while CPU evaluates the interlock. |
| Serial result latch | 0/4 | 3/4 | Rising edge, four-bit new serial value and gated four-bit result. The modulo-four frame count is recoverable by composition. |
| Quadrature position | 3/3 | 3/3 | Both sampled A transitions, direction from A/B and eight observable count bits. |
| Two phase taps | 1/1 | 1/1 | One four-bit counter drives both taps. |
| Peak since clear | 0/2 | 2/2 | Five-bit comparison and enabled bank with priority clear. PIO can hold the bank. |
| Recursive byte mix | 0/3 | 2/3 | Eight-bit feedback and XOR mixing. Polynomial selection is visible as connected operations. |

### New independent images

The third column counts identified units from the precommitted reference. Mixed means a concrete RP2040/RP2350A configuration with residual CPU work. The corresponding C replay covers 9,073 samples per available image. Each mixed configuration is separately replayed for 9,025 samples using assembled PIO words and a digital SIO field model. No board was connected. All rows with a recovered graph have JSON, HTML, sampled RTL and the FPGA core placement report. [Exact circuit IDs, widths, assignments, prices and speed evidence](baseline/bio2spec-circuits.json)

| Function | BIO bytes | Direct units | Concrete RP mapping / unresolved behavior | Official pad trace |
|---|---:|---:|---|---|
| Falling-strobe instrument | 88 | 2/2 | Six-bit parallel bank and falling detector. PWM + one PIO SM, zero CPU calls/sample. | PASS |
| Level alarm | 68 | 2/3 | Both unsigned thresholds. Hysteresis remains a pair of connected muxes; CPU. | PASS |
| Magnitude of adjacent difference | 76 | 2/3 | Eight-bit previous sample and magnitude comparison. CPU handles both subtractions and selection. | FAIL, half-clock 939 |
| MSB-first gated history | 64 | 1/2 | Level enable and bank. Mixed PIO storage; right-shift recurrence lacks a semantic label. | PASS |
| Three-of-four quorum | 96 | 1/2 | Threshold observable, population sum remains multiple adders. Mixed INTERP. | PASS |
| Saturating inventory | 116 | 0/2 | Add, decrement and control nets. CPU reproduces the interior recurrence; saturation and mutual exclusion need composition. | FAIL, half-clock 923 |
| Independent nibble stores | 76 | 0/3 | Recurrent implicit Quantum wait at 0x38. No single-sample placement. | FAIL, half-clock 969 |
| Gated scan window | 76 | 3/3 | Six-bit wrap in one PIO worker; CPU handles live compare and gate. | PASS |
| Illegal motion alarm | 144 | 3/4 | Two-bit history, change detection and priority-clear latch. PIO/INTERP with residual direction logic. | PASS |
| Gray angle decoder | 52 | 1/1 | Four verified output truth tables implement one decoder. CPU or sampled fabric. | PASS |
| Phase-gated receiver | 120 | 3/4 | Rising edge, three-bit count and output gate. Right-shift recurrence is assembled from basic nets; mixed PIO holds the bank. | PASS |
| Confidence qualifier | 112 | 2/3 | Input comparison and live threshold selection. Mixed INTERP. The saturating recurrence requires composition. | PASS |

The two-pin motion alarm also admits a mathematical one-bit reload/decrement realization. At that width a saturating decrement and a clear have identical outputs. The assignment passed PIO replay. Calling the original application a timer on this evidence would give a misleading semantic label. No credit for a countdown is included in its recognition score. For earlier initialized CPU results with failed official traces, the digital recurrence still has its stated initialized semantics.

## Four implementation examples

Each row uses one RP2040 or one RP2350A. CPU operation counts are operators retained in the C DAG; local packing, MMIO, FIFO service and GPIO publication incur extra instructions. The static code-size columns below use the actual Cortex-M0+ `bio_step` object, with symbolic peripheral calls in the test ABI. Cortex-M33 and full linked disassemblies are in the build results.

| Application | Full CPU → alternative CPU word ops | Implementation | Full CPU → residual static instructions | M0+ ideal whole-CPU update cycles |
|---|---:|---|---:|---:|
| Parallel sample/hold | 11 → 0 | PWM0A / GP0; PIO0 SM0, 16 instruction words. Samples trigger + bus together, publishes the previous word one SM cycle later. | 18 → no service routine | 30–31 |
| Retriggerable pulse | 16 → 12 | One SM, 10 words, two TX + one RX per update; reload takes precedence. Adding INTERP for the input field reduces residual word operations to 10. | 30 → 21 (PIO); 26 with INTERP | 47–48 |
| Interlocked PWM | 12 → 8 | One SM, six words for the phase, INTERP0 lane 0 extracts duty, CPU evaluates compare and interlock. | 20 → 30 | 25 |
| Serial result latch | 29 → 23 | Three SMs share seven instruction words. INTERP0 lane 0 plus residual software shift and frame logic. | 40 → 111 | 48–62 |

The serial placement demonstrates why an operator reduction can cost additional instructions. There is no measured throughput gain for that partition. Conditional register workers take 6–7 PIO clocks, the wrap worker 6 and the reload worker 7–8, before FIFO stalls. At a target system clock of 120 MHz the autonomous capture supports sample rates `120000000 / (DIV × counts)` with integer DIV 1–255 and counts 32–65536. The fastest modeled setting is 3.75 Msample/s. Logic after snapshot publishes the previous word one SM clock later. Synchronizer aperture, pin propagation and the actual BIO clock are unknown. At the bench setting a 120 MHz SM tick is about 8.33 ns.

The linked SDK firmware provides a second measurement. For serial capture on Pico the full and mixed `bio_step` symbols contain 60 and 170 static instructions. On Pico 2 they contain 35 and 105. Pico's mixed 5-bit countdown has 38 linked instructions in `bio_step`, including three backward FIFO polling branches. In other builds the linker can remove the separate symbol after inlining. The linked inventory records the surrounding service function separately. Memory arbitration, input synchronization and FIFO or PWM wait time remain open timing conditions.

The catalog's matching 500-unit manufacturer quotes give IC subtotals of USD 0.80 for RP2040 and USD 0.90 for RP2350A. The offload and all-CPU alternatives on the same part have the same IC subtotal. Flash, clock, power components and assembly remain outside it. The ECP5 sample cores for the four rows used respectively 11/25, 145/35, 23/7 and 23/18 combinational sites/FFs after out-of-context place and route. The 5-bit bounded countdown still has a 32-bit word implementation on fabric. Out-of-context frequency is a register-domain result. [Catalog quotations](../technology/deployment/devices.json) · [RP2040 timing table 82](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=73)

## Large input and retained failures

The nonlinear filter occupies 4,076 bytes. The normalized word DAG has 1,398 nodes in both builds. The BDD budget stops after 168,191 nodes at word 94 in both. The new analysis retains 1,378 demanded nets, including 580 logic, 288 comparison, 145 shift, 144 arithmetic, 144 mux and 77 wire/constant nodes. One internal word has eight variable feedback bits. The rest of the register bank describes the pad interface. No source-level filter peripheral is inferred. An all-CPU sample implementation and synchronous FPGA core are available. A new deadline-qualified discrete or MCU peripheral filter has yet to be demonstrated.

Three interleaved warm runs on this machine gave old/new median CLI times 0.17/0.19 s and median peak RSS 38,204/37,836 KiB. Competing jobs were present. The single cut miter and the all-net miter timed out at their 120 s SAT budgets. Exact enumeration of the synthesized support is a separate proof. The cut miter depends on eight prior state bits and eight sampled input bits. It checks all 65,536 valuations, invariant closure, pad data, OE and observable feedback, with zero counterexamples. The net-by-net miter likewise checks the entire synthesized support. The exhaustive helper refuses oversized support. The earlier SAT TIMEOUTs remain recorded.

For the 3/12 oscillator, a passive PC trace on the official RTL shows the core waiting at 0x20, release at half-clocks 419–420, GPIO read at 423, and an implicit Quantum operand (decoded rs2=20) at 0x2c by half-clock 441. The core is still there for the next release at 931–932. At 933 the one-update-per-Quantum C reference expects data/OE 4096/4096 and the official pads are 0/4096. The report now exposes both wait sites and counts two visits between retired reads. Elapsed-time equivalence remains open. The older upstream blink uses increment/branch at 0x24–0x28 and decrement/branch at 0x38–0x3c. Its pin delay comes from instruction retirement. The event frontend rejects the observable SSA cycle at x11_3. No timer replacement was inferred for it.

Passive traces of the three new failures distinguish startup from recurrence. For image 3, the initialization jump at 0x20 stays halted with encoded rs2=20 at both releases. Image 6 shows the same pattern at 0x28. Both jump forward 20 bytes, and the expected pad changes precede entry to the initialized sample computation. Image 7 enters its loop, reads GPIO at 0x18 and waits again at the shift by 20 at 0x38. Its independent nibble enables cannot be represented by the current one-update-per-release model. The frozen pad comparisons retain the first difference for each case.

## Reproduction and source ownership

From the repository root, use the Rust toolchain and the test tools in the allocation/decomposition guides. Python, Zig/LLVM, the RV32 binutils, Pico SDK, Arm GCC, Yosys and nextpnr are used by optional evaluation flows. The normal Rust CLI reads the listing without these test tools.

```bash
cargo build --release --locked
cargo test --all-features --all-targets --locked
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo fmt --all -- --check

out=build/spec-circuits
suite=tests/spec/circuits/independent
python3 tests/spec/decomposition/freeze.py "$out/independent" "$suite/manifest.json" --suite "$suite" --recognizer 9df8dca
target/release/bio2rtl spec "$out/independent/1/program.dis" --cpu-paths -o "$out/instrument"
tests/spec/circuits/qualify.sh "$suite" "$out/independent" target/release/bio2rtl "$(command -v pioasm)" "$(command -v yosys)"
python3 tests/spec/circuits/prove_nets.py "$(command -v yosys)" "$out"/independent/[0-9]*/analysis
python3 tests/spec/circuits/publication.py "$(command -v yosys)" "$out"/independent/[0-9]*/analysis
python3 tests/spec/decomposition/cohort_rtl.py target/release/bio2rtl "$out/independent" \
  ../bio-sim build/handshake/sram-oracle --suite "$suite" --trace-failures
```

To inspect a complete example without compiling the C evaluation corpus, extract a verified input and run the normal CLI. From the repository root:

```bash
mkdir -p build/circuit-example
tar -xJf docs/baseline/bio2spec-circuits-evidence.tar.xz -C build/circuit-example independent/1/program.dis
cargo run --release --locked -- spec build/circuit-example/independent/1/program.dis -o build/circuit-example/selection
```

For the development corpus, use `tests/spec/decomposition` and its own manifest's recognizer revision in the same commands. `mutations.py` changes edge polarity, enable, shift, comparison, priority, connection, value phase and residual CPU publication. It retains seven SAT witnesses and one C counterexample. `publication.py --mutate` independently tests a next-bank publication in place of the old bank. `prove_pio.py` symbolically interprets the assembled worker instructions. `audit.py` independently checks the equations attached to reviewed units. Physical PIO pin timing, bus arbitration and mixed-service WCET remain open.

| Maintenance change | Source of truth |
|---|---|
| Instruction and GPIO meaning, wait detection | Existing machine decoder, timing module and `word_updates/gpio/{mod,sampled}.rs` |
| Observable bits, old-state demand, cut boundaries | `word_updates/gpio/{cone,cuts}.rs` |
| Word normalization, edges, reload and aggregate capture | Shared word graph; `word_updates/gpio/functions.rs`, `spec/{recognition,sample_bank}.rs` |
| Explicit sample RTL and residual C | `word_updates/gpio/{cuts_sv,cuts}.rs`, `spec/cpu.rs` |
| New device or implementation template | `technology/deployment/devices.json`, `spec/{partition,sample_bank}.rs`; reservations use `spec/search.rs` |
| Timing and report presentation | `spec/{strobe,cpu_paths,report}.rs`; both report formats read the same result |

Dedicated IC/STM32/AVR catalogs and upper-function allocations remain available. This change adds concrete RP subgraph implementations. General fixed-function register packages with enables, arbitrary arithmetic-to-peripheral covers, guaranteed mixed CPU service, arbitrary dynamic pin directions, and instruction-timed cycles require further models. [Hardware bench procedure](../tests/spec/circuits/BENCH.md)


## Regression evidence

The baseline and final Cargo runs used the same locked targets and features. All 132 baseline test names remain in the final 134 passing tests. The five event netlists, including their support variants, have unchanged cell counts and areas. Replays cover both load layouts for five wide and three timed programs, 15 alternate C circuits with 308 transactions each and the eight previously passing C initialization proofs. The three cycle-projected designs match their saved state-transition tables and mapped cells. Each has 12 direct official traces. Wide L4 remains UNKNOWN and the five historical startup failures retain their recorded status. The two previously deployed ULX3S designs have identical core RTL and bitstream hashes. The user confirmed divider function on the board. Physical I²C testing and physical measurements on these new Pico implementations are NOT_TESTED.

The compressed evidence includes the generated English reports, C and PIO sources, assembly, counterexamples and `verified.json`. Within each cohort `N/analysis/report.html` shows selections for image N, and `N/cpu/report.html` adds Arm object analysis for supported updates. Logs in the archive use checkout-relative paths. The local `build/spec-circuits/pico-firmware.zip` includes 16 ELF/UF2 pairs for four applications and two implementations on each board. [Evidence archive](baseline/bio2spec-circuits-evidence.tar.xz) · [Wiring and measurement procedure](../tests/spec/circuits/BENCH.md)
