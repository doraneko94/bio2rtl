# Selecting chips from connected BIO circuits

Start with a linked BIO listing. The report gives the actual parts, pins, registers, remaining software and transfers per update. An implementer can use a partial assignment to size a circuit. The product speed, board interface and startup qualification have separate results. No purpose label or chip choice is an input.

```bash
cargo build --release --locked
target/release/bio2rtl spec tests/spec/parallel.dis -o build/selection
```

The English report is `build/selection/report.html`. Open it locally. For the applications below, extract the evidence under a new directory and open the individual reports. Each HTML has a matching JSON beside it. For example, `development/8/cpu/report.html` compares serial implementations, `independent/4/analysis/report.html` shows a right-shift register package, and `held-out/7/cpu/report.html` shows the timer assignments. [Results by image](baseline/bio2spec-cover.json) · [Generated reports, source, disassembly and proof logs](baseline/bio2spec-cover-evidence.tar.xz)

```bash
mkdir -p build/selection-evidence
tar -xJf docs/baseline/bio2spec-cover-evidence.tar.xz -C build/selection-evidence
```

The evidence archive has SHA-256 `fbd4709f1ba9960f9d36aa6668a370def552eaec07ca3c658e6e57e148280fab`. It includes 94 checked HTML/JSON pairs. The separate local `build/spec-cover/pico-firmware.zip` contains six ELF/UF2 pairs and has SHA-256 `81705afdc3ac9af9a0b98a03194f1c627de9836c2bc9cb350ed0e6dcc86cea94`.

## Which implementations are worth building?

| BIO | Concrete implementation | What is covered | Remaining work |
|---|---|---|---|
| Conditional six-bit parallel hold, independent/1 | SN74LV273A ×1 + SN74LV157A ×2. Six FF lanes share rising CLK, active-low clear and a feedback/data select. | The wiring miter reassembles the emitted mux and D/Q pin connections and proves all six next bits. At 3.3 V ±0.3 V the catalog budgets 41 ns for the internal clock-to-Q, data mux and setup path at the stated load. | Generate the sampled falling-edge enable, meet data/select setup, initialize and publish the pins. The existing RP2040 autonomous alternative uses PWM0A and one SM, with an internal sample-rate model up to 3.75 Msample/s. |
| Gated right shift, independent/4 | SN74LV595A ×1. SER on pin 14. Logical bits 0 through 7 read physical pins 7,6,5,4,3,2,1,15. | Eight next bits agree on a qualified shift. SRCLK clocks the shift stage, RCLK clocks the output stage. At the catalog voltage and temperature the minimum high/low clock widths are 6.5 ns and serial setup is 4.5 ns. | Supply qualified rising SRCLK, a correctly phased RCLK, OE and clear sequencing. Board skew and response to short inputs are open. |
| Six-bit gated phase comparator, independent/8 | STM32G031K8 ×1, TIM3 CH1 on PA6, 16 MHz timer clock, PSC=15, ARR=63, CCR1=threshold. Alternatively AVR32DA28 ×1, TCA0 WO0 on PA0, or ATtiny402 ×1, TCA0 WO0 on PA3, PER=63, CMP0=threshold, 1 MHz timer tick. | Counter initialized for first comparison at 1. The example generates 15,625 periods/s, 64 phase positions, threshold 0–63. Static in-range comparison verified. In the held-out asymmetric case PER/ARR=31, low window=9 ticks and period=32 ticks (31,250 periods/s). | The sampled interlock, preceding-result publication and any live threshold delivery must meet their deadlines. Wrap-buffered duty updates cannot directly consume arbitrary per-sample changes. The timer clock is a target configuration. |
| Two compares of the same phase, shared_pwm / aligned_pwm | One AVR32DA28 TCA0 with CMP0/1, WO0/1 on PA0/1, or one STM32G031K8 TIM3 with CCR1/2, CH1/2 on PA6/7. | Two roots share one phase owner. The independent-period variation generates no shared two-channel cover. | Check the external sampling and output phase. The modeled ATtiny402 package route has a single available channel in this template. |
| Retriggerable pulse, development/6 | RP2040/2350A ×1, one PIO SM for reload/hold/decrement and CPU for edge detection and publication. Optional INTERP field extraction. | 7–8 worker clocks without FIFO stalls. From 16 full-CPU word operations to 12 with PIO or 10 with PIO+INTERP. Transfers 0, 12 or 24 bytes/update respectively. | No directly equivalent analog one-shot established. Per-trigger programmable width, sampling, restart priority and service timing need validation. |
| Serial frame latch, development/8 | RP2040 or RP2350A ×1, full CPU or three PIO SMs sharing a worker program, plus CPU. The packed alternative puts the enable bit and data in one FIFO word. | Compiled code, assembled instructions, bitwise transition checks, and digital replay. Numeric comparison below. | Measure end-to-end timing and input pulse capture. The sampled serial rule alone does not establish SPI conformance. |

Package and timer assignments are partial. The detailed rows give every lane, cut operand, residual operation net and outstanding connection. The catalog has no comparable price for the complete *new* dedicated or STM/AVR assemblies. For a design using one RP, at 500 pieces the recorded manufacturer IC subtotals are USD 0.80 for RP2040 and USD 0.90 for RP2350A. External flash, supplies, crystal, passives, assembly and firmware are unpriced. Neither the full BOM nor a price advantage over Baochip can be calculated. These are catalog snapshots, not live offers. [TI SN74LV273A](https://www.ti.com/lit/ds/symlink/sn74lv273a.pdf) · [TI SN74LV157A](https://www.ti.com/lit/ds/symlink/sn74lv157a.pdf) · [TI SN74LV595A](https://www.ti.com/lit/ds/symlink/sn74lv595a.pdf) · [STM32 reference manual](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf) · [AVR32DA28 pin multiplexing](https://onlinedocs.microchip.com/oxy/GUID-16F5E27A-59F0-45F6-A80B-11D134E7327C-en-US-16/GUID-A7F733C9-DB47-4648-90B3-75618ED282E0.html) · [ATtiny402 datasheet](https://ww1.microchip.com/downloads/en/DeviceDoc/ATtiny202-204-402-404-406-DataSheet-DS40002318A.pdf) · [RP pricing source](https://www.raspberrypi.com/news/rp2350-now-available-to-buy-a-high-performance-secure-microcontroller-for-your-next-project/)

### Whole-service comparison for the serial frame latch

| One MCU per design | CPU word operations | SMs | FIFO + INTERP payload/update | Pico linked update / service instructions | Pico 2 linked update / service instructions |
|---|---:|---:|---:|---:|---:|
| Full CPU | 29 | 0 | 0 + 0 B | 60 / 121 | 35 / 81 |
| PIO + INTERP + CPU | 23 | 3 | 36 + 12 B | 170 / 302 | 105 / 198 |
| Packed PIO + CPU | 25 | 3 | 24 + 0 B | 142 / 297 | 90 / 193 |

Prefer the full CPU version for a first serial build when minimizing transfers and keeping SMs available. Its known 500-piece IC cost ties the mixed build on the same MCU. The packed request saves 24 bytes per update over the previous mixed design and requires six shared PIO instruction words. The worker needs 5–6 SM clocks per exchange before FIFO stalls. Each of three calls includes a synchronous reply before subsequent dependent CPU work. Payload excludes status polls, instruction fetches, PWM service and pin accesses. At 120 MHz one internal tick is about 8.33 ns.

The service observes PWM wrap, samples SIO, publishes the preceding result, then computes the new result. At least one sample interval separates a snapshot and its scheduled publication. The emitted isolated serial CPU object has a 48–62 cycle zero-wait path on M0+ under the stated SRAM and no-interrupt assumptions. The linked firmware starts in XIP flash. Flash refill, bus arbitration, polling/IRQ delays, raw-wrap flag coalescing and FIFO backpressure have no demonstrated joint upper bound. No guaranteed maximum sampling frequency or pad response time follows from these instruction counts. In particular the example timer setting does not guarantee every wrap is serviced. [RP2040 bus and memory system](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=16)

## Previously reviewed independent images, now development tests

On the separate, older 28-unit corpus the original upper-level scorer still recovers 7/28 on both binaries. On the subsequent 32-unit corpus the unchanged rubric had 20 direct, nine manually composed and three uncovered units. Eight former compositions now have a typed group or a proved command port of that group. SAT checks the previously specified signal equations. For the inventory counter a separate miter proves equality of the emitted increment guard with the reviewed guard and exclusion of simultaneous increment and decrement. The remaining composition is a qualified two-input transition. The three previously uncovered units on image 7 have a retired-read diagnostic only.

| Image | Previously direct → now direct / expected | Group or outstanding boundary | Official startup trace |
|---|---:|---|---|
| Falling-strobe hold | 2 → 2 / 2 | Six-bit storage and falling-edge guard | PASS |
| Two-level latch | 2 → 3 / 3 | Set at ≥48, clear at ≤17, otherwise hold | PASS |
| Sample difference | 2 → 3 / 3 | Unsigned larger-minus-smaller, eight bits | FAIL |
| Gated serial history | 1 → 2 / 2 | Eight-bit right shift, serial GPIO1, separate enable | PASS |
| Four-input quorum | 1 → 2 / 2 | Four distinct one-bit terms, sum 0–4, with nested sums share operands | PASS |
| Saturating inventory | 0 → 2 / 2 | Five-bit bounded up/down 0–31 and mutually exclusive commands | FAIL |
| Two nibble stores | 0 → 0 / 3 | Additional implicit wait between reads | FAIL |
| Gated phase window | 3 → 3 / 3 | Modulo-64 phase/compare gets timer offers | PASS |
| Transition alarm | 3 → 3 / 4 | Qualified two-input transition remains composite | PASS |
| Four-track Gray decode | 1 → 1 / 1 | Existing Boolean outputs | PASS |
| Phase-gated receiver | 3 → 4 / 4 | Rising sampled edge, eight-bit right shift, existing frame gating | PASS |
| Confidence qualifier | 2 → 3 / 3 | Count 0–15 with clear on idle and a separate live threshold | PASS |

## New independent evaluation

The production recognizer and allocator were fixed at `cbe40a5`. Twelve single-core C images, native probes, compiler options, expectations and the scoring rubric were fixed at `8149fc9` before evaluation. The reference build is `7f924e4`. Both binaries received identical disassemblies. The test driver alone reads labels and expected values. One application uses an explicit modulo-12 wrap because the freestanding toolchain had no remainder runtime. Its machine image was fixed before either binary ran. [Rubric](../tests/spec/cover/independent/SCORING.md) · [Image hashes](../tests/spec/cover/independent/manifest.json)

| Image | Bytes | Direct before → after / expected | New typed signals or retained limits | Target-side configurations and official pads |
|---|---:|---:|---|---|
| Windowed peak pressure | 64 | 2 → 2 / 2 | Eight-bit peak and unsigned compare | RP full CPU or mixed, PASS |
| Twelve-position serial receiver | 132 | 0 → 1 / 3 | Eight-bit left shift. Rising guard and modulo-12 have signal matches only | Retired reads only, FAIL |
| Slew-limited actuator | 88 | 2 → 2 / 3 | Both unsigned comparisons, combined up/down slew remains composite | RP full CPU, PASS |
| Contact persistence | 68 | 0 → 1 / 2 | Left shift matches observed history, three retained FF bits vs four-bit reference value | Retired reads only, FAIL |
| Acknowledged event tally | 104 | 0 → 0 / 2 | Falling-edge update with priority acknowledge and saturation remains composite | RP full CPU, PASS |
| Calibrated difference | 88 | 3 → 3 / 3 | Load command, eight-bit enabled offset and subtraction | Three-package hold cut, RP full CPU or mixed, PASS |
| Asymmetric blanking | 76 | 2 → 2 / 3 | Five-bit phase and lower comparison. Upper window remains composite | STM or AVR phase/compare cut, RP full CPU or PIO+CPU, PASS |
| Rounded envelope | 80 | 0 → 0 / 2 | Weighted sum and rounded history remain composite | RP full CPU, PASS |
| Two-credit inventory | 112 | 0 → 0 / 3 | Unequal steps and constrained enables remain composite | RP full CPU, PASS |
| Invalid symbol latch | 108 | 1 → 1 / 2 | Alarm memory. The published gate describes only one output | RP full CPU or mixed, PASS |
| Paired window extrema | 120 | 0 → 0 / 2 | Two extrema share reload. The min/max updates remain composite | RP full CPU, PASS |
| Muted warning stretcher | 120 | 1 → 1 / 2 | Retrigger count, with a conservative 32-bit mask vs three-bit range | RP full CPU or mixed, PASS |

| Metric | Before | After |
|---|---:|---:|
| Complete source application named | 0/12 | 0/12 |
| Direct typed units by the frozen rule | 11/29 | 13/29 |
| Additional signal matches requiring interpretation | 13/29 | 16/29 |
| Direct units also matching expected width | 10/29 | 11/29 |
| Unique typed root on the finite oracle | 11/29 | 13/29 |
| Correct explicit edges for the two separately scored input edges | 0/2 | 0/2 |
| Units used in at least one concrete binding | 5/29 | 6/29 |
| Fixed IC / MCU peripheral / PIO unit coverage, alternatives overlap | 0 / 0 / 5 of 29 | 1 / 2 / 5 of 29 |
| Complete initialized CPU computation | 10/12 | 10/12 |
| Complete CPU-free package or peripheral design | 0/12 | 0/12 |
| Complete speed/electrical qualification | 0/12 | 0/12 |

Each reference unit has 6,096 sample values per analyzed transfer. The 29 matched signals include two images with an extra wait. Their sample values have no established one-Quantum timing. Width mismatches are visible above. Across the three newly emitted compound groups, both shifts and the phase comparator match their reference signals on the trace. For the contact-history group the reported storage width is three while the expected logical history is four. The single-root metric tests uniqueness on these traces. Application-wide circuit minimality and precision over unlabelled internal nodes are unscored. The strict direct score is 44.8%, below 80%. The CPU-inclusive, initialized logical construction rate is 83.3%, above 70%. Five of the twelve also have a complete mixed logical placement exercised by assembled-worker/native differential tests. Ten full-CPU programs pass 9,073 independent differential samples each and 512 observations from official BIO startup. All ten have a numeric M0+ isolated object-path model; zero have a closed whole-service speed or measured electrical compatibility. Zero unconditional product qualifications were emitted, so the denominator for a false qualification rate is zero. All candidate physical tests are NOT_TESTED.

## Startup and scale

The sampled word recurrence requires instruction retirement, while Quantum release enables a core clock edge. Startup reachability, sequential digital equivalence after initialization and wall-clock pad observations are distinct. Initialization may stall before the sample. A recurrent implicit wait now preserves the read-to-read word transfer, ordered pad-write sites and wait counts, with elapsed time unknown. It receives no single-tick schedule or whole-product qualification.

| Image | Pinned RTL observation under the 512-release fixture |
|---|---|
| Earlier 3/12 oscillator | First pad mismatch at half-clock 933. One read visit. Halt observed over 1, 4 and 507 release windows at PCs 32, 44 and 48 respectively. |
| Sample difference / saturated inventory | No read visit. Two release windows at the initialization jump PC (32 / 40), then 510 at its destination (52 / 60). |
| Two nibble stores | One read visit. A shift with encoded second operand 20 creates an implicit wait. Four release windows at PC 56 and 507 at successor PC 60. |
| Two optimized encoders | Both remain before the first read over 512 releases; no output changes. |
| New twelve-position receiver / contact persistence | Both reach the read once. First pad mismatches at half-clocks 901 / 977. Each spends the final 507 release windows halted at the successor to the implicit wait. |
| Upstream blink | The trace records 258 data/OE transitions in 262,144 half clocks. Once active, GPIO21 has observed high intervals of 512 or 1,024 half clocks and low intervals of 512, 1,024 or 1,536, including startup. The nested instruction loops have a live SSA cycle. No periodic replacement or fixed pulse-width guarantee was derived. |

With the same blink image and Quantum divider 64, the observer recorded 766 data/OE transitions in the same 262,144 half clocks. Both high and low intervals of 256 and 384 half clocks occurred. The autonomous observer records pad transitions on the pinned reference core. It does not use the generated word model. The periodic RTL backend requires a proved autonomous schedule, and the cycle quotient needs a closed observation domain. Neither prerequisite has been proved for the nested blink loop. All existing from-start failures remain available as counterexamples.

The 4,076-byte nonlinear program retains 1,398 word nodes, 1,378 circuit nets and 1,301 arithmetic, logic, shift, mux or comparison nodes in both versions. The local bit budget is exhausted at word 94. No new named compound group is emitted. Under its original invariant, complete Boolean support enumeration of 65,536 assignments each found zero differences for both the cut and net miters. The two RP CPU models remain available. Three interleaved CLI runs took 0.23–0.27 s and 38,288–38,428 KiB before, 0.23–0.30 s and 38,312–38,472 KiB after. These shared-host observations include tool startup and report writing.

## Reproduction and maintenance

Use the pinned BIO simulator, Pico SDK 2.2.0 and Arm tools, Zig 0.16.0, RISC-V binutils, native C compiler, Yosys, pioasm and Verilated pad oracle for the evaluation. These are test dependencies. A normal listing-only selection runs in Rust. From a configured development checkout:

```bash
source build/hackathon/qualification/proof-env.sh
source build/spec-platform/arm-env.sh
export ZIG_GLOBAL_CACHE_DIR="$PWD/build/spec-generality/zig-cache"
cargo build --release --locked
bash tests/spec/cover/qualify.sh build/spec-cover-replay target/release/bio2rtl \
    build/spec-allocation/pioasm "$BIO2RTL_PROOF_YOSYS" ../bio-sim build/handshake/sram-oracle
target/release/bio2rtl spec build/spec-cover-replay/7/program.dis --cpu-paths -o build/blanking
cargo fmt --all -- --check
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo test --all-features --all-targets --locked
```

On a separate system pass the corresponding tool paths to the script and make the pinned reference's `json.hpp` visible to the C++ compiler. The script rebuilds each machine image, checks its hash, runs the analyzer, compiles emitted C and PIO, checks the physical bindings and reconnected logic, and records successful and failed official traces. Use the same listings with a binary built from `7f924e4` for the paired control. The archived run identities include the executable hashes. A second run in an empty output directory recompiled the 12 images and reproduced both the full unit scores and the official pad-result JSON byte for byte. All six UF2 files regenerated from the archived serial report matched the original SHA-256 hashes on this toolchain. The serial board builds use `BENCH_METHOD='Sampled circuit partition'` and `BENCH_PARTITION='packed PIO'` with the existing Pico build script. The wiring and stimuli match the serial row in the board procedure. [Pico bench procedure](../tests/spec/circuits/BENCH.md) · [Earlier circuit and verification workflows](BIO2SPEC_CIRCUITS.md)

To rebuild the serial ELF and UF2 files after extracting the archive, use the generated C/PIO files in the serial report directory. On this checkout:

```bash
source build/spec-platform/arm-env.sh
export PATH="$PWD/build/spec-generality/official-tools/bin:$PATH"
bash tests/spec/cover/serial-firmware.sh build/selection-evidence/development/8/analysis \
    build/serial-firmware -Dpicotool_DIR="$PWD/build/spec-generality/official-tools/lib/cmake/picotool"
```

| Change | Maintenance entry point |
|---|---|
| BIO semantics, GPIO retirement and waits | Existing machine decode, `timing/analysis.rs` and `word_updates/gpio/sampled.rs`; strict one-tick callers retain their original contract. |
| New compound circuit | `spec/groups.rs` reads the shared cuts, word updates and BDD bit functions. Cut IDs retain boundary and member nets. Alias guards are compared as Boolean functions. |
| New part or timer/PIO implementation | `technology/deployment/devices.json` supplies physical pins and limits. Extend a method in `spec/cover.rs` or `spec/partition.rs` for a new device capability. Search stays in `spec/search.rs`. |
| Resource or timing comparison | `spec/service.rs` accounts for synchronous exchanges and unknown service segments. `spec/cpu_paths.rs` reads real object paths. `spec/report.rs` presents the shared result data. |
| Proof and scoring | `tests/spec/cover/check_cover.py`, `review.py`, `score.py` and `results.py`. The test-only pin tables and original C equations are independent oracles. |

The TR-1um cell mapper shares Boolean gates once technology-neutral word behavior has been lowered. That representation no longer encodes a sampled read, a timer counter's phase or CPU/PIO transfers. Selection therefore reuses the word graph, cut liveness, simultaneous state update and Boolean functions before gate mapping. It does not introduce a BIO instruction interpreter. Catalog search reserves a physical state owner once per selected cover, with a 256-visit bound. It models one timer instance in this pass and the first applicable device for each dedicated part model. More catalog entries alone do not provide arbitrary interconnect, reset sequencing or software service guarantees.

Five event designs retained their core/support cell counts and areas. The two ULX3S core files and bitstreams are byte-identical to baseline. The two load modes passed L3 for all five wide and all three timing designs; all 15 alternate C circuits retained their mapped cells and all eight previously passing L3 conditions passed. Three cycle-projected settings retained their transition-table hashes. Historical startup FAIL and wide L4 UNKNOWN remain. All 134 prior Rust test names passed again, plus one new test. A four-step publication mutation could not expose an eight-edge frame error; 20 clocks gave a witness. A separate retained-net miter incorrectly propagated an unsigned mask into an arithmetic right shift. Isolating the signed result corrected the test harness. The original witness and corrected proofs are archived. Neither adjustment changed the frozen recognizer. The user-confirmed ULX3S Clock Divider result and I²C board status NOT_TESTED remain in force.
