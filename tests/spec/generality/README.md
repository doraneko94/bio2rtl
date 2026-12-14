# Choosing parts from compiled BIO programs

Run `bio2rtl spec program.dis -o build/choice` and open `build/choice/report.html`. The first table describes the behavior recovered from the machine code. The comparison gives chip counts and quoted IC subtotals on separate purchasing terms. Expand the implementation options for wiring, clock settings, instructions, unresolved functions and assumptions. `report.json` contains the same analysis. A one-chip configuration with a complete sampled transfer can still have an unverified deadline. All replacement MCU and discrete hardware tests in this evaluation have status **NOT_TESTED**.

[Compact machine-readable results](../../../docs/baseline/bio2spec-generality.json) · [English reports, generated source and proof logs](../../../docs/baseline/bio2spec-generality-evidence.tar.xz) · [Pico wiring, UF2 loading and measurements](BENCH.md)

## Designs generated from machine code

| Input and size | Functions identified | Implementation a designer can try |
|---|---|---|
| Frequency meter, 120 B | 4-bit window timer, 32-bit rising-edge count, snapshot | One RP2040 or RP2350A. Include the expiry edge before saving and clearing. Publish the observed result bits. |
| Pulse width, 104 B | 32-bit saturating current width and retained 32-bit previous result | One RP using core 0, PWM wrap and SIO. Read any of four result bytes during the next pulse. Clear has first priority. |
| Quadrature encoder, 84 B | 8-bit count on both A edges, direction from B | One RP core publishes the observed high count bit. B-only changes hold the count. This input implements two counts per A period. |
| Live PWM duty, 52 B | 4-bit post-increment phase compared with a four-bit GPIO setting | One RP core. All 16 settings may change on every sample. A zero setting holds the output Low. |
| Complementary PWM, 92 B | Two 16-sample waveforms with separate phases | One RP, PWM0A/GP0 and PWM1A/GP2, no PIO or CPU service after setup. Both start Low. Each output stays High for six samples with two both-Low samples between pulses. |
| Terminal pulse, 76 B | Every fifth sampled falling edge, one High sample, then rearm | One RP, PWM0A sample clock and one full-speed PIO SM with 21 words. GP1 input and GP2 pulse. The previous sampled result is published first. |
| SPI receiver, 120 B | No named SPI function recovered | One RP core runs the full sampled logic, including active-low select, eight rising-edge shifts and the single observed result bit. No dedicated SPI configuration or guaranteed bitrate. |
| I²C expander | I²C target, address, directions, values and release from finite bus transactions | Neither TCA9534 nor MCP23008 directly implements the measured register interface. The independently recompiled source variant encounters a frontend limit. |
| Encoder driving PWM, 116 B | Encoder recognized. The PWM relation remains in the observable logic | One RP core. The low four count bits set duty, and seven count bits are published. |
| Frequency meter driving serial output, 140 B | Retained transfer, no named complete decomposition | One RP core. A completed window loads a shift word. A falling edge on a second sampled input shifts it. |
| Pulse width gating a PWM pair, 144 B | One fixed waveform recognized. The result-dependent output remains in the transfer | One RP core. A retained width below three samples suppresses the second PWM output. |

The ten developer C programs each passed 9,073 comparisons of the generated sample update against the independently host-compiled source. The emitted SDK polling loop also passed 4,097 digital GPIO publications per program using the pin assignments in its report. This checks direction, initialization, sampling, staged output and preservation of a separate driven pin. For the same ten machine images the official four-core BIO RTL and the host reference agreed on driven values and enables at every half-clock of a 512-Quantum run. The simulation uses one active core, 1 MHz reference and 256 clocks per sample. Each output trace changed during the run. The I²C fixture uses a separate event-based test. [C fixtures](programs.c) · [SDK pin model](cpu_startup.c) · [Official pin observer](pads.cpp)

Running the previous and current releases on identical machine-code listings gave a hardware comparison as well. The fifth-edge pulse gained two complete conditional placements, one per RP part. Complementary PWM kept its two PIO options and gained two autonomous PWM options. The previous release emitted no sampled CPU kernels for the ten C programs. The current release emitted one per RP target for each program. [Same-input comparison](compare_cohort.py)

Compiling four fixtures at both `-O1` and `-O2` produced eight machine images different from their `-Os` originals. Six retained their function names and each passed 9,073 sampled comparisons. The two encoder builds encountered a phantom Quantum wait at PC 0x24, and produced no kernel. Renaming the file and all symbol annotations preserved the features and placements on all eight images. [Optimization and symbol regression](optimization.py)

The software configuration uses one PWM slice to pace one update on core 0. It reports the executable update, live pins, retained state and number of Boolean decisions. Flash, bus contention, missed PWM wraps and the worst service time remain unqualified. A clock setting can be exact while its CPU service deadline remains open. The per-part published 500-piece reel quotes used here are USD 0.80 for RP2040 and USD 0.90 for RP2350A. They exclude external boot flash, clock, power and assembly. The dedicated IC quotes below use a different order quantity. [Catalog and price conditions](../../../technology/deployment/devices.json)

| Sampled C implementation | Input / driven pins | Boolean decisions per generated update |
|---|---:|---:|
| Frequency meter | 1 / 8 | 270 |
| Pulse-width meter | 4 / 8 | 1,603 |
| Quadrature count | 2 / 1 | 147 |
| Live duty | 4 / 1 | 31 |
| Complementary PWM | 0 / 2 | 17 |
| Fifth-edge pulse | 1 / 1 | 695 |
| SPI receive | 3 / 1 | 31 |
| Encoder driving PWM | 2 / 8 | 217 |
| Frequency meter driving serial output | 2 / 8 | 378 |
| Width gating PWM | 1 / 2 | 1,495 |

Each count is the number of distinct decision nodes emitted in the straight-line C implementation. ARM instruction count and worst-case cycles depend on compilation and execution conditions. Constant driven pins count toward the physical connector requirement.

### Timing and resource choices

| Behavior | Discrete | STM32G031K8 / AVR32DA28 | RP2040 / RP2350A |
|---|---|---|---|
| Sampled independent counters plus periodic output | Counter channels, capture, reset and publication registers. Five ICs for two 4-bit counters and the periodic output. | External clocking alone does not implement the observed counter bus and publication order. | PWM strobe, shared PIO code and optional external counter. Eight one-bit counters plus toggle now fit on RP2040. |
| Static PWM, periodic output and relative phase | No new discrete PWM allocation qualified. | Prior shared-period example uses TIM3 CH1/CH2 or TCA0 WO0/WO1. Different timers have a separate start-alignment obligation. | Compare channels share a slice only when period and initial counter agree. Distinct slices can start with one enable-mask write. |
| Windowed capture and terminal pulse | No new complete discrete proposal for the C examples. | Automatic capture, save and GPIO publication remain open. | Existing eight-sample capture has a PIO placement. The C frequency meter has a CPU placement. Terminal-count PIO covers rising/falling templates where its graph guards hold. |
| Wide meter, quadrature and dynamic settings | Logic/timing model for a complete assembly is missing. | No complete timer-capture plus transfer-to-pads mapping for the 32+32-bit meter. | Generated CPU transfer with fixed output enables. Meter also has a symbolic update proof. |
| I²C target | Specific register witnesses exclude direct replacement by the two catalog expanders. | No complete target firmware and deadline model. | Open-drain target service and timing are outside the fixed-direction CPU backend. |
| 32/64-bit cascades | Prior ideal-model carry-chain proof covers the tested most-significant-bit taps. | Atomic readout of multiple timer stages remains open. | Arbitrary multiword publication and a general DMA schedule remain open. |

For the nine-function BIO the **RP2040** uses two banks, four SMs and 15 instruction words in each, plus two PWM slices. Inputs are GP1,3,…,15 and their outputs GP2,4,…,16. GP0 provides the strobe, GP18 the autonomous periodic output. One setup write starts the counters. Modeled sample rates are exactly `120 MHz / (D × N)` for integer D=1…255 and N=32…32768. That is approximately 14.36 Hz to 3.75 MHz on a discrete set. A given input can contribute at most one falling edge every two sampled values. Once running, the periodic edge leads the strobe by one PWM tick, or D system clocks. The original nine-SM RP2350A option remains available. The lowest observed chip-only 100-piece discrete configuration has LTC6900 ×1, SN74LV393A ×4, SN74LV273A ×2 and SN74LVC1G74 ×2.

For the complementary pair, the 120 MHz system clock is divided by 120. Sample rates are `1 MHz / K`, K=1…4096. At K=1 the PWM counter TOP is 15, both compare levels are 6, and initial counters are 15 and 7. This gives a 62.5 kHz waveform in the digital model. The terminal pulse worker instead runs at 120 MHz. It publishes the previous pulse one instruction after its input test and stages a new terminal pulse five ticks after that test. Synchronizer delays, pad-to-pad skew and electrical minimum pulse widths require measurement. For arbitrary input phase, High and Low each need more than one sample period plus the unresolved aperture to guarantee observation.

### Proofs and I²C witnesses

* CBMC compared the actual generated C against independent 32-bit arithmetic for the original meter and the new compiled meter. The initialized state and one step from arbitrary current count, previous count, input and staged output establish the sampled invariant by induction. It covers saturation, holding the previous word, clear priority and all four byte selections. Separate bounded proofs compare the generated updates with the original C on independently symbolic inputs. The live-duty, encoder-driven PWM and width-gated PWM cases span 17 samples each. The serial receiver spans 34 samples, enough to exercise two eight-bit frames. A wrapping mutant fails for each meter.
* The generated complementary-PWM startup routine runs against a digital register model at K=1, 3 and 4096. The test checks each intermediate timer tick, both output levels and preservation of an unrelated running PWM slice during simultaneous start.
* The assembled third-edge and fifth-edge PIO workers passed 4,096 publications apiece. Both phases of the pre-existing capture case passed 8,192 digital capture/clear/hold transitions each. Conditional bounds for host clock, synchronization and reset are in each report.
* After reset, send START, write address, selector, repeated START, read address, read one byte, master NACK and STOP. On the address-matched 0x20 BIO, selector 1 returns 0x00 while TCA9534's Output Port starts at 0xFF. Selector 3 returns 0x20 while MCP23008's DEFVAL starts at 0x00. The original 0x42 image also differs in address. New trials change the payload itself to 0x2B, exercise writes and external drives, and check ACK and SDA release. In the register probe JSON, each true element of `ack_high` means SDA was Low during SCL High on that byte's ACK clock. These finite witnesses suffice to disprove direct replacement. Full protocol timing, all register side effects and an MCU replacement remain open. [TI SCPS197D, Tables 5–7](https://www.ti.com/lit/ds/symlink/tca9534.pdf) · [Microchip DS20001919F, Tables 1-2 and 1-3](https://ww1.microchip.com/downloads/aemDocuments/documents/OTH/ProductDocuments/DataSheets/MCP23008-MCP23S08-Data-Sheet-20001919F.pdf)
* The developer C expander changes address to 0x24, exchanges DIR and OUT, and changes ID to 0x3C. Generic RV32I compilation yields 1,948 B / 487 instructions and encounters a BIO phantom FIFO read at 0x34. The BIO-specific errata toolchain yields 1,270 B / 556 instructions and encounters a nonconstant GPIO direction clear. Both diagnostics remain visible. Neither gets the cached behavior of the original image.

## Independent evaluation and scale

The recognizer was frozen at `2b3b06a` before the five held-out programs were built. The final placement and presentation changes retained that recognizer. Three programs came from separately written C source and two from the pinned official bio-sim tree. All use one core. The sample is deliberately small.

| Held-out program | Bytes / instructions | Recognized | Complete digital sample kernel |
|---|---:|---|---|
| Fan control | 56 / 14 | Five-bit live PWM, settings 0…31 | Yes |
| Hysteresis alarm | 96 / 24 | Unclassified | Yes |
| Seventh falling-edge indicator | 84 / 21 | Unclassified for this compiled counter update | Yes |
| Upstream invert | 64 / 16 | Unresolved GPIO relation | No |
| Upstream blink | 68 / 17 | Observable SSA cycle | No |

On replay after the autonomous GPIO recognition change, the same 68-byte blink image yields a periodic function with 32 High and 40 Low instruction retirements. The official compressed 40-byte build also yields this function. The table preserves the original holdout scores. [Current validation](../../../docs/compiled-ic/README.md#公式bio-simの付属プログラム)

One of five intended functions received its correct name, with zero incorrect names. Three of five produced concrete, sample-level CPU implementations and passed 9,073 native checks apiece. Zero of five had a qualified physical implementation or guaranteed external timing. The independently compiled seventh-edge indicator illustrates the remaining sensitivity to equivalent control flow, despite successful third- and fifth-edge examples. [Held-out evaluation](holdout.py)

The scale test uses one 4,096-byte instruction bank. Each filter stage conditionally changes an observable nonlinear accumulator, and each calibration branch handles another reachable ADC code. No padding or unreachable blocks contribute to the reported sizes.

| IMEM target | Filter bytes / word nodes | Time / peak KiB | Calibration bytes / word nodes | Time / peak KiB |
|---|---:|---:|---:|---:|
| 25% | 1,024 / 492 | 0.08 s / 36,688 | 1,016 / 592 | 0.01 s / 16,068 |
| 50% | 2,032 / 949 | 0.09 s / 36,828 | 2,048 / 1,197 | 0.01 s / 18,888 |
| 75% | 3,068 / 1,398 | 0.09 s / 37,708 | 3,068 / 1,790 | 0.02 s / 20,652 |
| Near full | 4,076 / 1,830 | 0.10 s / 38,240 | 4,088 / 2,384 | 0.03 s / 23,100 |

The shared frontend recovered one word transfer for every case. All four filters exceeded the 160,000-node bit-function budget. Their word expressions remain available, and they produce no full proposal. All four calibration programs produced CPU kernels. Each passed 1,026 checks including every nine-bit input ascending and descending. None has a named ADC peripheral allocation. Durations include CLI output and are observations on one host.

### Search measurements

Release binaries analyzed identical listings in separate empty directories on the same machine, interleaved over three runs each. The table uses medians for wall time and peak RSS. Complete multisets count labeled component-type selections up to exchange of equivalent counter lanes. Different assignments can still have different physical or timing qualifications.

| Independent counters + periodic output | Nodes before → after | Complete multisets | Search time, whole CLI | Peak KiB | Fewest discrete ICs, USD subtotal at 100/part |
|---|---:|---:|---:|---:|---|
| 2 | 22 → 21 | 10 → 10 | 0.0199 → 0.0172 s | 20,076 → 20,536 | 5, 5.99320 |
| 4 | 256 cut off → 57 complete | 33 → 35 | 0.2038 → 0.0744 s | 120,376 → 38,628 | 7, 6.84930 |
| 8 | 256 cut off → 221 complete | 33 → 165 | 0.2174 → 0.2827 s | 136,124 → 134,600 | No complete discrete result previously, now 9, 7.54460 |

An independent labeled enumeration verifies the recipe sets for these cases. Skipping permutations is permitted only when bit width, taps, initialization and sampled edge agree and there is no shared input or timing dependency. The node limit remains 256. The eight-counter run takes longer and produces five times as many distinct recipes. Exhaustion only describes this catalog/profile search. Prices exclude passives and board costs.

## Current analysis boundary

A bare machine-code listing is sufficient for extraction. The sampled path requires one unconditional Quantum barrier, one GPIO sample and a tractable initialization/update region. Encoded BIO special registers are architectural inputs. General-purpose register identities, names, filenames and hashes do not select a replacement. Fixed-direction CPU generation checks the transitive cone, includes the initial values, and rejects conflicting pad directions. Independent inputs can share one sample and several updates can feed a later output. Multiple asynchronous event clocks, jointly interacting active cores, arbitrary polling/stack/control flow, runtime changes of PWM period or protocol mode, full-duplex SPI/UART classification and general DMA scheduling remain open. State algebra, frontend support, candidate availability, and physical qualification each have separate failure modes. [Maintenance guide](../../../docs/BIO2SPEC_ALLOCATION.md)

## Reproduce

The CLI requires Rust and the in-repository component database. Differential tests additionally use Python 3, a host C compiler, Zig with the RISC-V backend, GNU RISC-V binutils and GNU time. The hardware suites use the official Pico SDK 2.2.0, its pioasm, picotool 2.2.0, Arm GNU tools, CMake and Ninja. CBMC 5.12 with a SAT backend was used for the symbolic C checks. Official RTL replay uses the full Verilated wrapper from bio-sim commit `7e9c9615e1c900c7ddae1c4645a87078b217abc3`. Make the simulator's `json.hpp` available to the C++ compiler when using an external build of the wrapper. The ordinary Rust CLI has no Python or FPGA-tool prerequisite.

From the repository root, with the listed tools on PATH:

~~~sh
cargo build --release --locked
cli="$PWD/target/release/bio2rtl"
out="$PWD/build/spec-generality"
mkdir -p "$out"
"$cli" spec tests/spec/parallel.dis -o "$out/example"
bash tests/spec/qualify.sh "$cli" "$out/variants" "$(command -v pioasm)"
python3 tests/spec/legacy.py "$cli" "$out/legacy"
export ZIG_GLOBAL_CACHE_DIR="$out/zig-cache"
python3 tests/spec/generality/evaluate.py "$cli" "$out/practical"
python3 tests/spec/generality/optimization.py "$cli" "$out"
python3 tests/spec/generality/holdout.py "$cli" "$out/holdout" --bio-sim ../bio-sim
python3 tests/spec/generality/scale.py "$cli" "$out/scale"
python3 tests/spec/generality/expander.py "$cli" "$out/expander-c" ../bio-sim

src="$PWD/tests/timing/pulse_width"
mkdir -p "$out/meter-input"
(cd "$out/meter-input" && cp "$src/bio2rtl.toml" . &&
 riscv64-linux-gnu-as -march=rv32i -mabi=ilp32 "$src/meter.S" -o meter.o &&
 riscv64-linux-gnu-ld -m elf32lriscv -Ttext=0 -e _start meter.o -o meter.elf &&
 riscv64-linux-gnu-objdump -d -M numeric meter.elf > meter.dis)
"$cli" spec "$out/meter-input/meter.dis" -o "$out/meter"
python3 tests/spec/generality/prove_meter.py "$(command -v cbmc)" "$out"
python3 tests/spec/generality/official.py "$cli" "$out/practical" ../bio-sim build/handshake/sram-oracle
bash tests/spec/generality/firmware.sh "$out"
cargo fmt --all -- --check
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo test --all-features --all-targets --locked
~~~

Set `PICO_SDK_PATH` to the SDK checkout. If CMake cannot find an installed picotool, pass `-Dpicotool_DIR=/path/to/lib/cmake/picotool` to the firmware script. Run the two-version functional comparison with `python3 tests/spec/generality/compare_cohort.py /path/to/da7f54d-release/bio2rtl "$out"` and the timing benchmark with `python3 tests/spec/generality/benchmark.py /path/to/da7f54d-release/bio2rtl "$cli" "$out/variants" "$out/benchmark.json"`. The [bench instructions](BENCH.md) identify the UF2s, pin numbers, input sources, observable outputs and timing tests.

To inspect archived reports without building the tools:

~~~sh
mkdir -p build/recorded-generality
tar -xJf docs/baseline/bio2spec-generality-evidence.tar.xz -C build/recorded-generality
~~~

Open `practical/complementary/analysis/report.html`, `variants/nine_workers/report.html` or `holdout/index/analysis/report.html` beneath the extracted directory. The machine-readable index includes SHA-256 for the archive, generated firmware, and regenerated ULX3S functional RTL and bitstreams.

| Regression | Result |
|---|---|
| Rust, formatting and Clippy | 129 tests before and 130 after, zero failed or ignored. |
| Standalone selection | All 33 previous inputs rerun, plus the changed read-only I²C payload. |
| Five event circuits | Signal checks and all ten TR-1um core / supported I/O comparisons passed. |
| Five wide images | Each passed 308 official transactions and mapped-pin induction. All ten initialized L3 proofs passed across the two memory layouts. |
| Three timed images | All six initialized L3 proofs passed. Meter, PWM and timeout retained 597, 313 and 208 cells. |
| Fifteen C alternatives | Each passed 308 official transactions and mapped-pin induction. Core counts, area by cell composition, mapped hashes and official finite pin digests matched their baselines. All eight previously passing initialized L3 cases passed again. The other 22 official L3 cases retain their previous status. |
| Three cycle-equivalent configurations | The divide-by-four and two three-pulse-counter configurations passed the projected official checkpoint model and 12 direct traces each. Cell counts / areas in µm² are 406 / 1,514,268.96, 508 / 1,861,899.28 and 295 / 1,092,057.00. Both injected counter faults were detected. Independent proof of the entire official state projection remains open. |
| ULX3S | Functional RTL and bitstream SHA-256 match the divider and expander baselines. The existing owner-confirmed divider and the expander's NOT_TESTED hardware status carry forward. |

Wide cold-start L4 remains UNKNOWN and the five historical startup FAILs remain recorded. The reference-BIO proof, finite simulation, mapped-circuit induction, generated MCU code and physical measurements are reported separately.
