# Function recognition and component selection

This evaluation asks whether a developer can use a recovered circuit count, width, trigger and connection to choose parts. A sampled C implementation gives a separate answer about observable logic. Its presence alone earns no recognition or hardware-allocation credit.

## Results on unseen programs

The recognizer was frozen at `a1495d42869c153f2c6f210f392c09007be69f4d`. The reference C, expected functions, scoring contract, compiler options, listing and binary hashes were committed at `c49598a` before running the recognizer. All 12 are newly authored single-core applications, built with Zig/LLVM 0.16.0 at O1, O2 or Os. This is a task-specific convenience sample. It does not measure the distribution of other developers' firmware. The comparator is `504d6eb` on the identical 12 images. The old five applications are now development regressions. [Frozen definitions and scoring](../tests/spec/decomposition/SCORING.md)

| Metric | Previous compiler | Frozen recognizer |
|---|---:|---:|
| Correct reference primitive units | 4/28 | 7/28 (25%) |
| Correct emitted function nodes | 2/2 | 4/4 |
| Full circuit count, observable width and trigger | 2/12 | 4/12 |
| Complete external connections | 2/12 | 4/12 |
| Correct relative period where specified | 1/4 | 2/4 |
| Applications with a dedicated function placement | 0/12 | 0/12 |
| Complete hardware assignment | 0/12 | 0/12 |
| Physically qualified implementation | 0/12 | 0/12 |

The four correct nodes in the new run cover seven reference units. Unsupported and unrecognized cases remain in the denominators. Eleven programs reproduced all driven values over 9,073 native sample checks each. No wrong named node or false complete configuration was observed. The population of qualified complete configurations was empty, so a physical false-accept rate cannot be estimated. A timer used solely to schedule the CPU loop earns no dedicated-function credit. Both the 80% recognition target and the 70% complete-configuration target remain open.

| ID | Function in source | Bytes | Recovered and missed behavior | Cortex-M0+ / Cortex-M33 update instruction slots |
|---:|---|---:|---|---|
| 1 | 2-of-3 voter | 84 | One gate, all eight truth-table entries, inputs 0–2, output 12, next-sample publication | 15–19 / 11–14 |
| 2 | Parallel sample and hold | 68 | Rising detector and 8-bit enabled hold remain unnamed | 104–133 / 42–59 |
| 3 | Four consecutive high samples | 76 | Four-bit history and reduction remain unnamed | 28–31 / 23–24 |
| 4 | Configurable scan slot | 60 | One four-bit phase and live equality function, 16 ticks, threshold 0–15 from GPIO1–4, post-increment compare to GPIO12 | 14 / 12 |
| 5 | Oscillator high for 3 of 12 ticks | 76 | Implicit wait on a recurrent path. No single-rate transfer or implementation | — / — |
| 6 | Retriggerable programmable pulse | 104 | Rising detector, five-bit reloadable countdown and nonzero predicate remain unnamed | 22–27 / 19–23 |
| 7 | Interlocked adjustable PWM | 88 | Five-bit phase, live comparator and interlock remain unnamed | 20 / 17 |
| 8 | Framed serial latch | 132 | Rising detector, shift, frame count and latch remain unnamed | 22–37 / 18–29 |
| 9 | Quadrature position | 104 | Both A edges, B direction, eight observable bits, GPIO12–19 | 413–592 / 533–562 |
| 10 | Binary phase taps | 64 | One four-bit counter with taps 2 and 3 on GPIO12 and GPIO13, period 16 | 12 / 8 |
| 11 | Clearable peak detector | 64 | Five-bit unsigned comparison and priority-cleared hold remain unnamed | 18–19 / 13 |
| 12 | Byte whitening | 80 | Byte feedback, conditional XOR and input mixing remain unnamed | 21 / 12 |

In a separate run from cold host start, the pinned official BIO RTL matched the original C at data and output-enable pins for 512 sample periods on each of the same eleven applications. A time-driven external stimulus exercised all input bits. Image 5 differed at half-clock 933: GPIO12 was enabled on both sides, but C requested high and the RTL held low. The machine-level recognizer had declined this recurrent-wait program. Its counterexample remains in the evidence and the twelve-image denominator.

All eleven software paths use one RP2040 or one RP2350A, core 0, SIO and PWM wrap polling. Those logical implementations have open service deadlines. A full specification was extracted for four applications. None yielded a fully assigned dedicated solution on this cohort. Independent native comparison exercises the original C entry point and separately compiled generated kernel. The normal CLI took 0.01–0.23 s per image and used 12,736–54,948 KiB peak RSS. The separate object builds bounded all 22 update kernels in these eleven cases. Per-image wall time, RSS, allocation state, pin mapping, quotations and compiler object hashes are in the archived reports.

## Previous five applications and the two compiler variants

| Former holdout | What the previous compiler knew | Failure category and machine-level reason | New result |
|---|---|---|---|
| Fan PWM | Quantum phase plus live input compare, native CPU implementation | No former recognition miss. The target timer still needs a live update schedule (G). | 5-bit command on GPIO2–6, 32 samples per period, compare before increment. RP sampled CPU and partial compare-register mappings. |
| Hysteresis alarm | Count, held output and conditional updates, native CPU implementation | B/D/E. A bounded up/down recurrence and a second feedback word form one hysteretic element. The old carry test did not combine endpoint predicates with the post-update latch. | Saturation at 0 and 6, three state bits for the count, one held output, set at 6 and clear at 0. Verified over the reachable numeric interval and arbitrary input; generated sampled CPU also passed the native reference. |
| Seventh falling-edge pulse | Previous input, count, conditional clear, GPIO pulse, native CPU implementation | B/E. LLVM compares the prior count with 6. Firing also depends on a new falling edge. An equality with the tentative count alone missed this update. | Full guard, hold, terminal clear and one-sample pulse. The decoded arithmetic is 32 bits, the reachable count is 0–6. Concrete PWM plus PIO placements. |
| Upstream inverter | Corrected event relation, both input levels, observable pad data/direction | E. Edge-sequence recovery had no settled level-function fallback. | Truth table [1,0] over three reachable event states. The initial published value is zero for either input. One SN74LVC1G04 can reproduce settled behavior under a dwell condition. |
| Upstream blink | Listing, CFG and GPIO activity | A/H. The nested CPU delay loop leaves an observable SSA cycle at x11_3. The input-driven event frontend cannot establish a delay transfer. | No named periodic source, no assigned hardware and no CPU update. |

For the fan, the pad word is computed from `old_phase < command` and the next phase is `(old_phase + 1) & 31`. For the alarm, GPIO2 selects saturated increment or decrement. The next count sets GPIO12 at six, clears it at zero, and preserves the previous latch between those limits. For the index, `previous_high && !GPIO1` advances the count. A falling edge with previous count six clears the count and stages GPIO8 high; every other sample stages it low. The input, prior sampled level and count all contribute to that output. Each of these three images also passed 512 sample periods against the untouched official BIO RTL from host start, including output enable. The fan, alarm and index changed output 24, 14 and 54 times respectively. The upstream inverter uses a settled level relation. For blink no closed word recurrence with a validated period was obtained.

The O1 and O2 encoder listings contain a jump with a raw operand field equal to x20. The official core can stall on that field although JAL has no architectural rs2 operand. Analysis now preserves the instruction, distinguishes boot-only sites from recurrent waits and reports the recurrence conditional on reaching its first GPIO read. Both listings yield the same both-edge quadrature function and 9,073 initialized native comparisons each. A separate host-start trace from the pinned official RTL observed PC 0x24 then 0x38, zero visits to the sample at 0x3c, and zero output changes in 512 Quantum releases (262,144 half clocks). The initialized C trajectory changed output 38 times. Startup reachability remains UNKNOWN. This trace does not establish universal nontermination or silicon behavior. Delaying the expected live waveform by either one or two releases still produced counterexamples. Both traces are archived under `boot-check/`. No PC-specific rewrite or forced internal input is used.

## What the selected hardware can implement

| Application and part | Assignment and settings | Established range and remaining work |
|---|---|---|
| Seventh-edge beacon, RP2040 or RP2350A ×1 | PWM0A strobe on GP0. PIO0 SM0, 21 words, GP1 sampled input, GP2 pulse. X/Y initialized from 6. | At the proposed 120 MHz system clock the sample rate is 120 MHz divided by integer DIV (1–255) and period count (32–65,536). Maximum 3.75 Msamples/s for this template, maximum same-polarity edge rate half that. After synchronized strobe recognition the worker tests its input at tick 1 and publishes at tick 2. Publication trails the input test by one system tick (8⅓ ns at 120 MHz). Physical pad delay, startup phase and setup/hold are open. |
| Same beacon, all-CPU RP2040 | PWM wrap polling, SIO, full word transfer. | M0+ has 23–26 decoded instruction slots in the update. The independent M33 object uses an indirect return outside the bounded opcode model. Neither has a proved service period. |
| Pulse-width meter, STM32G031K8 ×1 | TIM2_CH1 on PA0 AF2, TI1 reset trigger, rising start, CCR2 falling capture. Example kernel 16 MHz, PSC=15, ARR=0xffffffff. | Nominal tick 1 µs, 32-bit free count. The BIO has a saturating current word, prior measurement and concurrent byte readout. Synchronized sampling, saturation, clearing, byte selection and publication need a timed service path. PARTIAL MATCH. RP2040 CPU uses 21–28 slots, RP2350A uses 17–22 for the sampled update. |
| Live PWM, AVR32DA28 / ATtiny402 / STM32G031K8 | The timer report binds TCA0 CMP0 or TIM3 CCR1 and a package pin. For 16 ticks at a proposed 1 MHz timer rate, PER/ARR=15 with compare equal to the 4-bit duty command. | Distinct sample rates 1 MHz/K, K=1…4096 for this 16-bit setup. Stable settings are representable. Mid-period command capture and compare-buffer update remain unqualified. RP all-CPU code uses 13 slots on each core architecture. |
| Upstream inverter, SN74LVC1G04 ×1 | A receives GPIO0, Y replaces GPIO1. | Settled truth table matches. Power-up output, input dwell and pad latency differ or lack a bound. No comparable quotation is registered for this proposal. |

A clock in those configurations is a target setup. All new held-out listings lacked a host-defined absolute sample frequency. No performance margin to an unknown product deadline is reported. For the same beacon at 500 units, the database records manufacturer IC prices of USD 0.80 for RP2040 and USD 0.90 for RP2350A. RP2040 also has a USD 0.70 quotation at 3,400 units. STM32, AVR and inverter alternatives have no comparable priced configuration in these reports. Flash, clock, supply components and assembly have unpriced items. Comparison uses matching order terms and distinguishes the IC subtotal from the BOM. [Device specifications and quotations](../technology/deployment/devices.json)

## Large transfers and proofs

| Nonlinear filter bytes | Old / new word nodes | New time (s) | New peak RSS (KiB) | New externally checked samples |
|---:|---:|---:|---:|---:|
| 1024 | 492 / 387 | 0.21 | 37,292 | 514 |
| 2032 | 949 / 736 | 0.18 | 37,572 | 514 |
| 3068 | 1398 / 1074 | 0.20 | 38,744 | 514 |
| 4076 | 1830 / 1398 | 0.18 | 38,716 | 514 |

The 4,076-byte filter retired-instruction upper estimate per iteration is 1,015. Its retained output/state cone contains 144 additions, 291 ANDs, 288 equality tests, one OR, 144 selects, one left shift, 144 right shifts and 288 XORs. The top demanded addition bit needs a nine-bit expression. These are shared DAG operators, not minimum physical gate or DSP counts. The decoded variable feedback mask includes eight bits of x3. A 32-bit multiplication is not inferred for an image that uses shifts and adds. No named filter block or dedicated-chip timing qualification was obtained. BDD construction stopped at 168,191 nodes; the previous run recorded only that it exceeded 160,000. The old 4,076-byte run took 0.10 s and 38,240 KiB; the new run took 0.18 s and 38,716 KiB. The smaller word graph did not improve elapsed time for this case.

A second live calibration workload at 4,088 bytes went from 2,384 to 1,376 word nodes and 23,100 to 20,288 KiB. All four nonlinear sizes passed 514 native sample checks each; all four calibration sizes passed 1,026 each. Seven independent Yosys miters compare the old and new decoded graphs on all 19 next words for arbitrary prior words and sampled input, including the whole 4,076-byte case. This verifies the normalization relation at the transfer boundary. Start reachability, physical timing and classification of the filter remain separate.

## Multi-core inputs

The launch regression covers two and four independent inverters, one shared input, overlapping outputs, the upstream two-core FIFO exchange, and two cores reading a common event. A changed binary paired with the original listing is rejected. Two or four settled inverter functions lead to tentative allocations of two or four SN74LVC1G04 packages. The graph retains one logical input shared by both readers in the fan-out case. Overlapping output drivers suppress combined wiring proposals. The upstream FIFO case exposes FIFO0 from core 1 to core 0 and FIFO1 in the opposite direction. The common-event case retains both readers and their control accesses. FIFO arbitration, event masks, joint initialized state, simultaneous publication, throughput and independent operating limits require a cross-core proof. All joint results are partial or unsupported. [Launch fixtures](../tests/spec/decomposition/multicore.py)

## Regression evidence

The Rust baseline passed 130 tests and the final build passed 132, with zero failures or ignored tests. Formatting and Clippy passed. All five event circuits retained their signals, cell counts and areas in ten core/support comparisons. The five wide programs completed 308 official transactions each and ten initialized L3 checks across both layouts. The three timed programs passed six initialized L3 checks. All 15 C alternatives matched their baseline cell composition, area, netlist hash and finite replay; all eight previously accepted C L3 cases passed again. The 32+32-bit meter induction and wrap mutations, four bounded symbolic application checks, PIO instruction replay, discrete package and cascade miters were rerun.

The three cycle configurations retained the same mapped netlists and all reference and product state counts. The rerun used the operand-aware checkpoint executable (`b00e4937…`); the earlier executable was `b61d116c…`. The full projected half-clock transition tables were byte-identical. Both executables separately passed the 12 direct traces for each table. Independent equivalence of all omitted official RTL state remains unproved. For both ULX3S designs the functional RTL and bitstream SHA-256 reproduced. The previous owner observation applies to the divider; no new FPGA or MCU board measurements were performed. I²C hardware remains NOT_TESTED.

The [results index](baseline/bio2spec-decomposition.json) contains the denominators, per-input diagnoses, costs, hashes and independent verification outcomes. Extract the [reports and evidence](baseline/bio2spec-decomposition-evidence.tar.xz) to read the English HTML offline:

```sh
mkdir -p build/recorded-decomposition
tar -xJf docs/baseline/bio2spec-decomposition-evidence.tar.xz -C build/recorded-decomposition
```

Open `previous-final/index/cpu/report.html` for the seventh-edge implementation, `heldout/4/cpu/report.html` for the live equality function, or `multicore/independent-4/report.html` for a four-core design. Paths are relative to the extracted directory. The bundle contains 1,039 evidence files, including 140 paired reports. `heldout/official-results.json` preserves the finite official trace results for every independent image.

## Reproduce

Use the project build prerequisites and the optional GNU Arm Embedded tools, Zig 0.16.0, GNU RISC-V binutils, a native C compiler and GNU time for this evaluation. Normal `spec` accepts only the machine listing and needs no purpose declaration. These Python programs are test drivers.

```sh
cargo build --release --locked --bin bio2rtl
cli="$PWD/target/release/bio2rtl"
out="$PWD/build/spec-decomposition"
python3 tests/spec/decomposition/freeze.py "$out/heldout" tests/spec/decomposition/manifest.json --recognizer a1495d4
python3 tests/spec/decomposition/run.py "$cli" "$out/heldout" --cpu-paths
"$cli" spec "$out/heldout/4/program.dis" --cpu-paths -o "$out/scan-example"
python3 tests/spec/generality/holdout.py "$cli" "$out/previous-final" --bio-sim ../bio-sim
python3 tests/spec/decomposition/multicore.py "$cli" "$out/multicore" ../bio-sim
cargo fmt --all -- --check
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo test --all-features --all-targets --locked
```

To reproduce the historical comparator, compile commit `504d6eb` separately and set `baseline` to its executable. Give the old CLI its own output directory for every input. The later multicore changes did not change the frozen single-core recognizer. The first-run reports at the frozen commit are archived.

```sh
for i in $(seq 1 12); do
    "$baseline" spec "$out/heldout/$i/program.dis" -o "$out/heldout/$i/baseline"
done
python3 tests/spec/decomposition/score.py "$out/heldout"
```

Use the [shared verification setup](../tests/spec/generality/README.md) for the pinned official BIO checkout, formal Yosys, Verilated oracle, Pico SDK and pioasm. After running the existing variants, optimizations and scale drivers in the same output layout:

```sh
bash tests/spec/decomposition/check_placements.sh "$out" "$PIOASM" "$BIO2RTL_PROOF_YOSYS"
bash tests/spec/decomposition/official.sh "$cli" "$out" ../bio-sim "$BIO_VERILATED_OBJECTS"
python3 tests/spec/decomposition/cohort_rtl.py "$cli" "$out/heldout" ../bio-sim "$BIO_VERILATED_OBJECTS"
python3 tests/spec/decomposition/prove_words.py "$BIO2RTL_PROOF_YOSYS" "$previous_generality_results" "$out" "$out/word-proofs"
bash tests/spec/decomposition/firmware.sh "$out"
```

## Pico and Pico 2 bench

Four ELF/UF2 pairs were built with Pico SDK 2.2.0 for the index beacon and hysteresis alarm. All four board tests are NOT_TESTED. Select the directory matching the board, disconnect driving sources, and hold BOOTSEL while connecting USB. Copy that board's `measure.uf2` to its mounted boot volume. This replaces the previous application in flash. Locate pin 1 on the official header diagram. Use a common ground (physical pin 3) and a 3.3 V stimulus. Use high-impedance analyzer inputs on outputs. [Raspberry Pi board and BOOTSEL guide](https://www.raspberrypi.com/documentation/microcontrollers/pico-series.html)

| Image under `build/spec-decomposition/firmware/` | Source → board | Board → analyzer | Trial and expected observations |
|---|---|---|---|
| `pico-index` or `pico2-index` | GP1, physical pin 2, starts low | GP0 pin 1 sample strobe, GP2 pin 4 pulse | Reset, send at least 21 falling edges. Hold each level for several strobes. Expect one sampled publication per seventh falling edge, one sample wide. Check that holding either input level generates no duplicates. Generated setup uses 120 MHz, DIV=1 and 32 clocks per sample. Capture several complete pulses. |
| `pico-alarm` or `pico2-alarm` | GP0, physical pin 1, starts low | GP1, physical pin 2 | The bench requests DIV=2 and 60,000 counts (1 ksample/s). From zero, six sampled highs set the latch; six lows from saturation clear it. Reverse direction partway and verify retention between endpoints. Check again after RUN reset. The CPU service rate remains to be measured. |

For a shared-source comparison, drive both input pins from the same generator and probe each implementation separately. Measure input, sample reference where exposed, output, phase and publication latency. Sweep the input phase and reduce pulse width through one sample interval. Record the narrower pulses that are missed, the measured clock, firmware hash and instrument resolution. Repeat after stopping and resuming the input. No maximum pad frequency or matching absolute BIO clock follows from these firmware builds.

## Maintenance and open work

| Change | Implementation |
|---|---|
| BIO decoding, raw operands and timing effects | `src/disassembly/machine.rs`, `src/timing/analysis.rs`. Both compilers share the decoded operations. |
| Quantum boot/recurrence and pad transfer | `src/word_updates/gpio/{mod,sampled,functions}.rs`. The static wait classification and official host-start reachability are separate. |
| Algebra, demanded bits and kernel | `src/word_updates/{expressions.rs,gpio/cone.rs}`, `src/spec/cpu.rs`. Conditional signed, carry and shift dependencies must survive specialization. |
| New functional rule | `src/spec/{recognition,capture}.rs`; event level functions reuse `src/deploy/behavior.rs`. The component catalog is independent of labels and source names. |
| New part or timer/peripheral placement | `technology/deployment/devices.json` for device and quotation data, `src/spec/{allocation,timer}.rs` for reusable mode and timing constraints. |
| New PIO template or speed comparison | `src/spec/{pio,strobe,pico}.rs`; exercise assembled instruction words, pin routing and publication latency in the existing PIO test driver. |
| CPU path/latency model | `src/spec/cpu_paths.rs` reads GNU Thumb disassembly. It rejects cycles without a proved bound, calls and unmodeled control. An eventual whole-service WCET must also account for flash/SRAM, bus/interrupt interference and pad access. |
| Host project composition and rendering | `src/spec/multicore.rs` owns launch discovery and cross-core links. `src/spec/report.rs` renders the same data as JSON. |

Algorithm coverage is limited by recurrence cutpoints, bit budgets and insufficient subgraph recognition of reload, shifts and accumulation. Representing a full PWM duty update through a register buffer, saturating 32-bit capture plus readout, unbounded FIFO exchange, arbitrary multi-rate waits and cross-core event scheduling still needs implementation and proof. SPI framing/CPOL/CPHA, UART framing, full MCU I²C slave compatibility, dynamic period/divider/mode coverage and CPU/DMA worst-case service remain open. Known I²C register/address transaction incompatibilities remain recorded. No deadline failure or electrical incompatibility was inferred merely from a missing model. Full BOM price and product electrical limits are unknown. Existing wide L4 UNKNOWN, old startup FAIL and untested I²C hardware keep their previous status.
