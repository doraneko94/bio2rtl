# Selecting a prototype from a BIO listing

This developer guide reproduces model validation using tools installed separately. The standard `bio2rtl spec program.dis` command uses the embedded parts catalog and emits selection reports. Board images, external toolchains and SDK files stay in the local build directory. For source-only examples with the measured inputs and linked-performance evidence, see the [selection reports](chip-selection/README.md).


The opening tables in `report.html` show the required sampled behavior and the proposed parts. Each proposal identifies its resources, price basis, attainable sample rates and outstanding tests. A clock found in an adjacent project is accepted only if that project identifies the same listing. The English HTML and JSON come from one result. [Nine comparison reports, listings, generated source and proofs](baseline/bio2spec-cross-chip-evidence.tar.xz) · [Selection results](baseline/bio2spec-cross-chip.json) · [Regression results and image hashes](baseline/bio2spec-cross-chip-checks.json)

## Compare production components

| BIO | Configurations | Conditional capacity in samples/s | Decision |
|---|---|---|---|
| Pulse-width measurement, 32-bit current and retained counts | RP2040 / RP2350A, one CPU and SysTick | 1,363,636 / 1,153,846 | At 1 MHz and Q=256 the source needs 3,906.25 samples/s. Both linked images can service this rate in their respective models. |
| Live four-bit duty setting | RP2040 / RP2350A / STM32G031K8 / AVR32DA28, one timer-paced CPU | 2,000,000 / 1,518,987 / 164,948 / 25,806 | Compare the required sample rate before buying. Divide the sample rate by 16 for the PWM carrier. The duty step is 1/16. |
| Falling-edge six-bit capture | One RP2040 or RP2350A with PWM0A + PIO0 SM0 | 3,750,000 on either | Autonomous capture and publication. All-CPU alternatives reach 1,558,441 and 1,276,595 respectively. The eight-IC circuit needs a hold-time correction. |
| Square wave and two independent four-bit falling-edge counts | Five discrete ICs, or an RP device with PWM and PIO | 10,000,000 nominal tuning limit / 3,750,000 | The installed 20 kΩ and DIV=100 give 100 kHz. Reaching the tuning ceiling requires a divider change. The five-IC circuit requires externally sequenced resets. |

The same regulated 3.3 V, DigiKey US, USD and 100-per-SKU purchasing tier gives component subtotals of **$1.29940** for AVR32DA28, **$1.65890** for STM32G031K8, **$4.88790** for RP2040 and **$5.46180** for RP2350A. The RP designs include the selected external flash, 12 MHz crystal, load capacitors, damping and supply parts. The flash alone contributes $3.40550. Smaller flash devices would require a separately priced board profile. Raw line items retain package, order code, delivery form and retrieval date. The BOM omits PCB, assembly, freight, and the common external supply. The five-IC parts, bypass and RSET total $6.10640 before its external reset source. Baochip lacks a corresponding assembled-component quote. [Component definitions, references and offers](../technology/deployment/devices.json)

Timing paths through the five-IC circuit run from sampled SN74LV273A state through a SN74LV393A counter to a publication register. The longest modeled interval is 19.5 + 26.5 + 6.5 = **52.5 ns** at zero skew. The hold check allows at most +1 ns capture-minus-launch skew on its shortest path. All eight complete numbered-pin designs from the previous run have a direct LV273A-to-LVC574A path. At the analyzed voltage, temperature and load the early data delay is 1 ns and the publication register requires 1.5 ns hold. Their modeled zero-skew hold margin is **−0.5 ns**. The six-bit 8-IC design has a 60 ns setup budget, the 20-IC serial receiver 105 ns, and the 22-IC counter alternative 120 ns. None has a qualified operating frequency on the current wiring. Settling time, actual clock distribution, reset recovery and input aperture still require board measurements. [Register timing](https://www.ti.com/lit/ds/symlink/sn74lv273a.pdf) · [Publication-register timing](https://www.ti.com/lit/ds/symlink/sn74lvc574a.pdf) · [Counter timing](https://www.ti.com/lit/ds/symlink/sn74lv393a.pdf)

The linked port analysis includes the unsuccessful and successful timer poll, GPIO acquisition, previous-result publication, state update, return and one guard cycle. At the default clock the STM32 PWM application requires 97 core ticks per sample, the AVR 155. Their 1 ksample/s bench setting gives 62.5 Hz PWM. The two instruction sets share the reachable-path calculation. The AVR decoder budgets conditional skips using the width of the skipped instruction, follows common return blocks in either direction and requires a trip-count proof before it summarizes a loop. The four capacity estimates use different conditional bus and instruction models. No measured or guaranteed board rate is available. [RP2350 instruction and bus timing](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf) · [STM32G0 reference](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf) · [AVR instruction timings](https://ww1.microchip.com/downloads/en/DeviceDoc/AVR-InstructionSet-Manual-DS40002198.pdf)

The same linked-service analysis produced the following additional conditional sample ceilings. An AVR backward jump may rejoin an earlier return block. The analyzer checks reachable edges and constant-count shift loops, including compiler aliases, in the linked object.

| Existing workload | STM32G031K8, samples/s | AVR32DA28, samples/s |
|---|---:|---:|
| Four-bit serial receiver and latch | 79,207 | 6,472 |
| Third falling edge produces a pulse | 136,752 | 19,047 |
| Saturation and acknowledge | 135,593 | 7,067 |
| Sample voting | 172,043 | 17,621 |

The selector first checks whether the configuration covers the required sample throughput. For alternatives meeting the deadline it prefers fewer chips and compares component spend on matching commercial terms. A raw listing without an associated clock retains a parametric source interval. A nearby single-core simulator command file can supply an exact integer Quantum divisor, snapped GPIO and FCLK when its loaded bytes match the listing. Conflicting clock settings, dynamic host writes and external clocks require further evidence. Eight of the nine original listings lack an absolute source rate. [Nine machine-readable comparisons](baseline/bio2spec-cross-chip.json)

## RP2040 service details

The following existing BIOs run the same initialized word transfer on one RP2040. The numbers come from the final uninstrumented Pico image with a 120 MHz system clock. They express processor throughput at the synchronized input. The phase of an asynchronous input and the voltage and timing at the external pins still need measurement.

| BIO | Work cycles, upper estimate | Minimum interval in core ticks | Conditional ceiling, samples/s | Other implementation worth evaluating |
|---|---:|---:|---:|---|
| 8-bit enabled capture | 63 | 78 | 1,538,461 | PWM0A and PIO0 SM0 reach 3,750,000 in their digital timing model |
| 6-bit enabled capture | 62 | 77 | 1,558,441 | Eight dedicated ICs with registered outputs |
| Third falling edge produces one sample of pulse | 58 | 73 | 1,643,835 | One RP CPU, one input and one output |
| Four-bit serial reception and latch | 116 | 131 | 916,030 | All-CPU uses zero accelerator payload |
| Sample voting | 45 | 60 | 2,000,000 | Seven dedicated ICs |
| Two counters and one square wave | 101 | 116 | 1,034,482 | The existing five-IC counter design and the autonomous RP templates |
| Variable duty, four-bit phase | 45 | 60 | 2,000,000 | Single AVR32DA28 or STM32G031K8 with a timer and CPU |
| Pulse-width measurement | 73 | 88 | 1,363,636 | Host specifies 3,906.25 samples/s |
| Five-bit saturating event tally with acknowledge | 64 | 79 | 1,518,987 | Test vector exercises acknowledge and a simultaneous falling edge |

### What the rates mean

Core 0 executes the SRAM-resident polling loop with maskable interrupts disabled. A SysTick wrap releases one update. The loop reads SIO GPIO, publishes the previous output with its direction and computes the next state. The rate calculation checks the linked dispatch, reachable instructions, state symbols and stack. On RP2040 it budgets the longest work path, five cycles for a just-missed poll, nine for dispatch and return to polling, and one guard cycle. The estimate assumes aligned zero-wait SRAM and no competing core, DMA, debug activity, exception or unexpected bus stalls. The busy-wait reserves the core even below the rate ceiling. COUNTFLAG coalesces missed wraps. Pico 2 uses its own conservative single-issue instruction-cost scenario with branch refill and data transfers. Its bus wait, exception and pad behavior still need qualification. Guaranteed board rates and measured rates are empty for both boards. [RP2040 datasheet, CPU and bus timing](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=73)

For an initialized BIO that completes one iteration per integer Quantum interval of Q core clocks, exact target settings have **fBIO = Q × 120 MHz / N**. N is an integer from the table minimum through 16,777,216. The synchronized input needs a stable level at a sample. For guaranteed all-phase detection in the timing model, each high and low interval must exceed the worst sample gap plus the input aperture and synchronizer uncertainty. The report supplies a conservative gap bound and a separate observation-to-publication window. Alternating polarity requires at least two samples per same-polarity event. Settled logic publishes the result one sample after acquisition. A throughput match alone leaves the pad phase and startup behavior open.

Only the pulse-width project among these nine supplies its original absolute clock. At 1 MHz with Q = 256 the period is 256 µs. SysTick LOAD = 30,719 gives that interval exactly at 120 MHz. The throughput margin is about 349×. In this model the highest compatible source clock is about 349.09 MHz, with discrete frequency choices and the original iteration-retirement condition. This figure expresses a target service budget. The physical capability of Baochip and strict zero-error pad timing have separate evidence. The other eight use 1 ksample/s for the supplied bench firmware. Their source frequency remains unknown.

For eight-bit capture, the shortest linked CPU work path already has 36 instructions. The autonomous PWM/PIO template can snapshot every 32 system ticks and publish one SM tick after its logical snapshot. It uses a PWM strobe routed to a GPIO read by PIO. Use that configuration's own pin map. For serial reception, moving the shift and latch to the coprocessor requires synchronized exchanges. Original Pico update symbols had 60, 170 and 142 static instructions for CPU, mixed and packed mixed, with 0, 48 and 24 accelerator bytes per update. In this build the ordinary all-CPU update is inlined. The startup/service symbols contain 132, 248 and 243 instructions respectively. In the separate SRAM service the all-CPU worker contains 76 reachable instructions and 61–75 executed slots per path. The mixed FIFO waits have no established upper bound. For serial reception the all-CPU service is the first prototype when the sample requirement fits its budget. The smaller packed transfer is useful when evaluating an accelerator design.

### Parts and common purchasing conditions

| Configuration | Quoted items per assembly in USD | Purchasing basis |
|---|---:|---|
| AVR32DA28-I/SO with two 100 nF and two 4.7 nF capacitors | 1.29940 | 100 per SKU, tube and cut tape |
| STM32G031K8T6TR with 100 nF and 4.7 µF capacitors | 1.65890 | 100 per SKU |
| Six-bit capture, eight ICs, eight bypass capacitors and a 20 kΩ resistor | 7.76000 | 100 per SKU |
| Eight-bit capture, nine ICs, nine bypass capacitors and a 20 kΩ resistor | 8.22910 | 100 per SKU |
| Pico SC0915 / Pico 2 SC1631 | 4.00002 / 5.00000 | 2,400 assembled modules, flash, clock, regulator and local passives included |
| RP2040 / RP2350A silicon | 0.80 / 0.90 | 500 chips, manufacturer reel |

Prices are recorded offers in the catalog. Bare-board configurations assume an existing regulated 3.3 V supply. PCB, carrier, assembly, programming, taxes and freight are outside the component sum. The sources do not establish a comparable Baochip assembly price. Tubes and cut tape retain their individual delivery terms. Comparable distributor baskets require a common seller, price class, date, currency and quantity with MOQ one. Reel and assembled-module prices remain separate. [AVR quote](https://www.digikey.com/en/products/detail/microchip-technology/AVR32DA28-I-SO/12396889) · [STM32 quote](https://www.digikey.com/en/products/detail/stmicroelectronics/STM32G031K8T6TR/18085729) · [Pico quote](https://www.digikey.com/en/products/detail/raspberry-pi/SC0915/13684020) · [Pico 2 quote](https://www.digikey.com/en/products/detail/raspberry-pi/SC1631/24627136)

The six-bit design uses one LTC6900 oscillator, one MCP100T-300I/TT supervisor, three SN74LV157A multiplexers, one SN74LV273A register, one SN74LVC1G74 and one SN74LVC574A publication register. The eight-bit design adds one SN74LV273A. Both include prior-sample publication and output enable. The board-level pin numbers, unused inputs, supplies and RSET connection appear in the configuration. LTC6900 with 20 kΩ and divide-by-100 gives a nominal 100 kHz. Input setup/hold, oscillator tolerance and loaded logic paths constrain its usable speed. [LTC6900 frequency settings](https://www.analog.com/media/en/technical-documentation/data-sheets/6900fa.pdf) · [Microchip supervisor](https://www.microchip.com/en-us/product/MCP100) · [TI publication-enable flip-flop](https://www.ti.com/lit/ds/symlink/sn74lvc1g74.pdf)

The general package backend takes the observable Boolean decisions and retained bits from the existing compiler. It preserves shared expressions, packs four multiplexers only when their select is common, and packs storage by common clock and clear. High-level counter and capture offers remain available alongside this mapping. The current search budget is 96 decisions and 48 zero-initialized state bits with fixed output direction. It generates a 22-IC alternative for the two-counter BIO. The existing counter-aware search produces the five-IC choice. Neither backend establishes a global package minimum.

Eight complete package configurations from six BIOs passed temporal induction on the reconnected numbered-pin models against the sampled word recurrence, including registered data and enables. Swapping a used mux's data pins yielded eight counterexamples. The oscillator and supervisor supply ideal clock/reset in the proof. Asynchronous reset recovery, glitches, metastability and the external load remain physical qualifications.

The variable-duty program uses PA0–PA3 for four setting bits and PA4 for its output. On STM32G031K8 LQFP32 these are package pins 7–11. TIM3 uses HSI16, PSC=0 and ARR=15999 for the 1 ksample/s demonstrator. On AVR32DA28 SOIC28 these are pins 22–26. TCA0.SINGLE uses the 4 MHz reset oscillator, DIV1 and PER=3999. Both targets have their own startup and internal flash. Both target firmware images linked. On the host the generated update and pin translation for each target passed an independent 2,048-sample comparison. The 1 kHz setting is a timer configuration. Interrupts, overruns, GPIO timing and actual maximum throughput on each device still need qualification. [STM32 datasheet](https://www.st.com/resource/en/datasheet/stm32g031k8.pdf) · [AVR data sheet](https://ww1.microchip.com/downloads/en/DeviceDoc/AVR32DA28-32-48-Data-Sheet-40002228B.pdf)

## Reproduce a report

From the repository root, unpack the frozen listing set and run the ordinary Rust CLI. The archive also includes representative generated reports for offline reading.

```bash
mkdir -p build/production-reference
tar -xJf docs/baseline/bio2spec-production-evidence.tar.xz -C build/production-reference
cargo build --locked
target/debug/bio2rtl spec build/production-reference/inputs/meter-input/meter.dis -o build/meter-selection
```

For linked Pico speeds and UF2 files, use Pico SDK 2.2.0 with its submodules, Arm GNU 10.3.1, CMake, Ninja, picotool 2.2.0 and Arm binutils on PATH. Set PICO_SDK_PATH to that SDK and point CMAKE_PREFIX_PATH at the installed picotool package if required. The package pin proofs also use native Yosys. The regression and board checkers use Python 3 and a host C compiler. The ordinary listing-only command runs in Rust. In this development environment the following commands select those installations.

```bash
source build/hackathon/qualification/proof-env.sh
source build/spec-platform/arm-env.sh
export CMAKE_PREFIX_PATH="$PWD/build/spec-generality/official-tools"
export PATH="$PWD/build/spec-generality/official-tools/bin:$PWD/build/spec-production/tools/avr-tools/usr/bin:$PATH"
target/debug/bio2rtl spec build/production-reference/inputs/meter-input/meter.dis \
    --pico-service --cpu-paths -o build/meter-linked
bash tests/spec/production/qualify.sh target/debug/bio2rtl build/production-reference/inputs \
    build/production-replay build/spec-production/tools
```

On a fresh installation omit the two local environment scripts and set the same environment variables to the installed tool locations. The optional fourth qualification argument points to a directory with `stm/Include` and vendor startup sources, `cmsis/CMSIS/Core/Include`, and the unpacked `avr-dfp` with its GCC device files. This run used ST device commit `7c77b7cbcee497dfbb5cc08f9562a80515e78013`, CMSIS 5.9.0, Microchip AVR-Dx DFP 2.8.343 and AVR GCC 5.4. Omit the fourth argument to skip the two vendor links. Each report contains the selected resources and firmware paths. The Pico folders contain `sdk/service.elf`, `sdk/service.uf2`, symbol addresses and disassembly. The port folders contain C, ELF, map and BIN or HEX when the vendor link runs. [Pico SDK](https://github.com/raspberrypi/pico-sdk/tree/2.2.0) · [ST device pack](https://github.com/STMicroelectronics/cmsis-device-g0/tree/7c77b7cbcee497dfbb5cc08f9562a80515e78013) · [CMSIS 5](https://github.com/ARM-software/CMSIS_5/tree/5.9.0) · [Microchip device packs](https://packs.download.microchip.com/)

## Bench procedure for Pico and Pico 2

Use the images under `bench` for marker captures. Hold BOOTSEL while plugging in the board and copy the correct UF2 to its USB mass-storage volume. For example, use `bench/serial-pico/service.uf2` on Pico, `bench/serial-pico2/service.uf2` on Pico 2, or `bench/packed-pico/measure.uf2` for the serial FIFO comparison. The regular ELF analyzed for timing has instrumentation disabled. Start the capture before releasing RUN or cycling power. Connect common GND (Pico header pin 3). Power the boards separately over USB and use 3.3 V logic. Keep each input driven at a known initial level. Probe GP22 (header pin 29) for the bracket around acquisition and publication. Observe outputs and inputs on the same acquisition timebase.

| Image | Generator → Pico | Pico → analyzer | Expected sampled output |
|---|---|---|---|
| parallel | GP0, GP1 | GP2–5 and GP6–9, GP10 | Two independent four-bit falling-edge counts modulo 16, GP10 toggles each sample |
| meter | GP0 gate, GP1–2 byte selector, GP3 clear | GP4–11 | Last nonzero high interval, saved on a low sample; clear has priority |
| hold6 CPU | GP0 trigger, GP1–6 data | GP7–12 | Six bits captured on a sampled falling edge |
| hold6 PWM + PIO | GP1 trigger, GP2–7 data | GP0 strobe, GP8–13 data | Same falling-edge recurrence; read data after the synchronized strobe and publication |
| hold | GP0 strobe, GP1–8 data | GP9–16 | Take a byte on a sampled rising edge and hold it |
| pulse | GP0 | GP1 | One sample asserted for every third sampled falling edge |
| serial or packed | GP0 clock, GP1 data | GP2–5 | Shift in one bit per sampled rising edge, latch after each four |
| tally | GP0 event, GP1 acknowledge | GP2–6 | Saturate at 31, acknowledge clears with priority over a falling edge |

Pico and Pico 2 header numbers for GP0–1 are 1–2, GP2–5 are 4–7, GP6–9 are 9–12, GP10–13 are 14–17 and GP14–17 are 19–22. The outputs above publish the previous sampled result. For a slow single-clock source, use Dabao PB4, physical pin 34, and the console firmware with `bio-loader --port PORT --console`. Issue `test clock start` and `test clock stop` in that console. Use a multichannel pattern generator or digital I/O instrument to drive the timed CSV for deterministic simultaneous and randomized inputs. Measure pulse widths and pad delays with an oscilloscope or logic analyzer of adequate bandwidth. [Pico pinout](https://datasheets.raspberrypi.com/pico/pico-datasheet.pdf) · [Pico 2 pinout](https://datasheets.raspberrypi.com/pico/pico-2-datasheet.pdf)

```bash
python3 tests/spec/production/bench.py stimulus serial build/serial-pattern.csv
# Export a change-only logic-analyzer capture with columns time_ns,gpio (bit n is GPn).
python3 tests/spec/production/bench.py decode serial build/capture.csv \
    --decoded build/serial-samples.csv --aperture-ns 50 --settle-ns 50
python3 tests/spec/production/bench.py check serial build/serial-samples.csv
```

Use measured acquisition and output-settling uncertainty for the two window arguments. Repeat for both implementations and reset between captures. The generator sweeps high/low durations from eight sample periods down to one quarter, then exercises simultaneous and random changes. Tally includes explicit saturation and priority cases. A reference run on Dabao should receive the same input pattern, with its own sampling instants and pin map recorded. For steady inputs, require zero output errors at the observed samples, the correct first driven result and the expected period count after restart. Inspect the pre-drive interval with a weak bias when checking high impedance. An ambiguous input transition within the acquisition aperture invalidates that bracket. Record the first mismatch, event-to-output latency and minimum accepted pulse widths separately. To measure a finite rate limit, vary the target sample period as well as the input frequency and repeat after reset. On unassociated inputs, change SAMPLE_COUNTS in the generated test project's wiring.h and rebuild the marker image. Record the exact UF2 hash, clock, voltage, load, analyzer resolution and tested interval for each run. The highest passing observed rate applies to that test. All physical results here are NOT_TESTED.

For the meter, the marker image runs at 3,906.25 samples/s. Use `--sample-ns 256000` for its nominal input sweep. The hold6 PWM test images are `bench/hold6-pwm-{pico,pico2}/measure.uf2`. Probe GP0 as the PWM output, hold the trigger and data stable over the sample aperture and allow the publication to settle. Select `--pwm-strobe` for this decoder. The generator can step pulse widths independently of the firmware clock. Set the analyzer aperture, settling, time resolution and maximum allowed inter-marker gap from the actual setup. Dabao can supply a single input edge. Use a multichannel generator and an analyzer with calibrated timestamp resolution when probing a parallel bus. Check both polarities and repeat from reset.

After acquiring a real trace, the checker can bind its observations to the exact instrumented UF2 and the source machine image. It rejects a changed capture, a different UF2 or a different source. The following arguments illustrate a 1 ksample/s run. Replace the example instrument, timing limits and file paths with the measurement setup.

```bash
python3 tests/spec/production/bench.py decode hold6 raw.csv --decoded samples.csv --pwm-strobe --aperture-ns 50 --settle-ns 100
python3 tests/spec/production/bench.py check hold6 samples.csv --manifest build/spec-comparison/bench/hold6-pwm-pico/manifest.json --instrument "analyzer ID" --resolution-ns 5 --max-gap-ns 1001000 --record test.json
target/debug/bio2rtl spec build/production-reference/inputs/independent/1/program.dis --bench-result test.json -o build/measured-hold6
```

The report keeps this finite operator observation separate from the linked production-image estimate. No hardware capture was supplied for this comparison.

## Origin, scope and maintenance

Passive monitoring of the pinned official RTL records instruction fetch address, readiness, RAM dead cycle and gated core edge. At original Q=256 six of 36 programs retained their existing from-start discrepancies. In the half-clock 933 case PC 48 coincided with 507 ready-low/dead-cycle-high fetch windows after a single GPIO visit. Two initialization jumps and three other recurrences have similar traces. At Q=254 all six cases again reached their sample zero or one times. Q=255, 257 and 259 allowed all six to progress. In the pinned RTL, the RAM clock updates the registered dead cycle even while the requested core clock is gated. A held valid request alternates ready on the RAM clock. Even-period releases repeatedly hit the same readiness phase in this fixture. These phase trials leave the original Q=256 failures in place. The optimized encoders also stall before their first read at Q=256. The double delay loop produces 258 and 766 pad transitions at Q=256 and Q=64 in 262,144 half-clocks. Its absolute schedule remains unresolved. The sampled recurrence and its package proofs apply after initialization. The failed source startup cases retain their original conditions. [Previous startup fixtures](BIO2SPEC_COVER.md) · [New passive observer and replay script](../tests/spec/production/startup.py)

Instruction, Quantum and GPIO semantics live in the existing disassembly and word-update modules. `spec/cpu.rs` shares the pin packing, update kernel and observable Boolean cone. `spec/discrete_capture.rs` binds pins and packs commercial gates into packages. TR-1um keeps its standard-cell and area optimizer. Add capabilities, pinouts and quotes in `technology/deployment/devices.json`. Target-specific firmware glue lives in `spec/sample_port` and `spec/pico_service`. `spec/cpu_paths.rs` checks linked instruction paths, `spec/procurement.rs` compares candidates on separate axes and `spec/report.rs` renders those same results. Existing tests cover the transistor-process cell counts and the two ULX3S bitstreams.

The production regression runs the linked-image and bench checks from the qualification script. To reproduce the passive phase experiment after building the previous official replay fixtures, use the following commands in the configured checkout. The first argument is the completed cover evidence directory with the six probe libraries and original images. Each run starts a fresh official model.

```bash
python3 tests/spec/production/startup.py build/spec-cover build/phase-recheck build/spec-production/startup/replay
cargo fmt --all -- --check
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo test --all-features --all-targets --locked
```

For the nine selected programs the two Pico targets produced 18 uninstrumented firmware images. The cross-chip run produced another 18 marker-enabled images on the two boards, covering seven CPU services, PWM/PIO capture and packed serial reception. The stored summary includes their SHA-256 values, regression results, pin-net counterexamples and the original-condition official RTL failures. The two ULX3S functional RTL files and bitstreams were rebuilt and compared byte for byte with the previous run. The Clock Divider's existing owner confirmation, the expander's NOT_TESTED result, the wide L4 UNKNOWN and the historical startup failures retain their original scopes.

The capacity control keeps the pulse-width machine image and changes only its host environment to 5 MHz, Q=1. This gives a 24-cycle target period against an 88-cycle modeled minimum. The configuration is marked over budget and sorted after the other candidates. It is a test-only host configuration.

```bash
bash tests/spec/production/negative_rate.sh target/debug/bio2rtl \
    build/production-reference/inputs/meter-input build/fast-rate-control
```

The previous, RP2040-focused run is under `build/spec-production/`. Its compact tracked archive carries the listings, selected reports, generated source, disassembly and one pair of proof/counterexample sets. Firmware download links resolve in the generated output tree. Re-running the pulse-width project from the extracted archive reproduced the Pico and Pico 2 UF2 hashes. A new operating system installation was outside this test.

The SHA-256 of the frozen input archive `bio2spec-production-evidence.tar.xz` is `0ab459997accd1c2ea393f7dad3e534a5d641ae04a06fb23e9009e6adcdead39`. The summary identifies the source and catalog Git objects independently of documentation-only commits.

## Reproduce the cross-chip comparison

This run's reports and firmware are in `build/spec-comparison/{meter,pwm,hold6,parallel,serial,hold,pulse,tally,vote}/`. Open `report.html` for each input. The JSON contains the same results, the linked-image hashes, the pin paths and their assumptions. Each priced configuration records the selected package and quantity. For RP-plus-external-logic designs the analyzer checks the same register and ripple-counter timing arcs against the PWM/PIO pacing ceiling. The two external SN74LVC1G74 devices have a 9.5 ns setup path and +1 ns hold margin at zero skew. The configurations using a complemented sampled clock to an SN74LV161A lack a characterized early path. The 5-IC design and the RP-plus-external-logic designs have a separate, incomplete subtotal pending the external reset implementation.

After extracting the listing archive and configuring tools as above, run:

```bash
bash tests/spec/production/qualify.sh target/debug/bio2rtl build/production-reference/inputs \
    build/spec-comparison build/spec-production/tools
python3 tests/spec/generality/evaluate.py target/debug/bio2rtl build/spec-comparison/practical
python3 tests/spec/production/ranking.py target/debug/bio2rtl \
    build/spec-comparison/practical/variable_duty/program.dis \
    build/spec-production/tools build/spec-comparison/rate-sweep
```

The ranking control takes both the disassembly and the adjacent binary produced by the existing RV32 C fixture build. The rate control uses three test-only host projects for one machine image. At 10, 40 and 200 ksample/s the first prototype changes to AVR32DA28, STM32G031K8 and RP2040, respectively. The original duty program has no associated absolute clock. For pulse-width measurement the captured source configuration, timer ceiling and modeled input acquisition gap are separate fields. The other eight programs retain a relative BIO timebase. The processor models give a ceiling on service throughput under their stated assumptions. No bound on external pad delay or universal Baochip clock range was established.

The timing models for linked machine code are in `cpu_paths.rs`, `pico_service.rs` and `port_service.rs`. Commercial-package arcs use the same catalog and the mapper's emitted wiring in `package_paths.rs`. `host_clock.rs` binds simulator settings to the loaded bytes. `pricing.rs` and `procurement.rs` group the component offers and rank the complete configurations. `bench.rs` imports finite measurement records.

The portfolio contains 109 implementation rows on nine listings. It has 45 numerical sample ceilings and 96 complete quoted BOM rows representing 12 distinct parts lists. One original source program supplies an absolute period, giving two linked-target throughput comparisons. Nine discrete and six mixed implementations have path timing results. A negative hold margin retains the setup-path evidence and leaves the operating rate open. No guaranteed or physically measured board rate has been recorded. The stored archive contains all nine English report pairs and the text artifacts. Rebuild for downloadable firmware. Its SHA-256 is `9f6d8e6539dc77bd9b8500d4e8c99950cd669cd3ecd75ee4c38c5e071151104a`. [Archived reports](baseline/bio2spec-cross-chip-evidence.tar.xz) · [Qualification and firmware hashes](baseline/bio2spec-cross-chip-checks.json)
