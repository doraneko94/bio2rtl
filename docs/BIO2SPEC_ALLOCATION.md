# BIO function extraction and component allocation

Run these commands from the root of [the submission branch](../README.md#get-files) in WSL Bash or Linux. For the counter and serial PDM, start with the [two demo reports](../README.md#reports). The commands below use a multi-function program and an I²C target.

```sh
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
"$BIO2RTL" spec tests/spec/parallel.dis -o build/spec-demo
"$BIO2RTL" spec examples/i2c_gpio_2bit/i2c-gpio-hw.dis -o build/spec-bus
```

The input is a listing with executable machine bytes. The parser checks the assembly against the bytes. The filename, user-defined symbol names and comments carry no functional classification. The optional adjacent project can supply a host clock when its declared program matches. With a bare listing the clock and actual input frequency are unknown. The command needs no HDL, PDK, board, external solver, purpose file or network connection. The older `deploy` command keeps its product qualification and EDA workflows.

## Reading a proposal

Open `report.html` locally. Select an ID under **Functional architecture** to locate a function. **Discrete IC solutions** separates complete candidates from partial implementations. **Microcontroller solutions** shows the rate check and GPIO assignments for each implementation. **Verification and limitations → Unresolved behavior** lists gaps in the model. Keep `architecture.svg` and `report.json` next to the HTML. The JSON records the machine-image and catalog digests, source expression graph and individual conditions. Use a fresh output directory to archive a run.

| Report field | Meaning |
|---|---|
| `functions.features`, `connections` | Machine-derived function instances, bit significance, triggers, output taps and shared sample clock. IDs link to component assignments. |
| `clock` | Host configuration or unknown. Relative periods are in Quantum sample ticks. |
| `evidence`, `residual` | Checked relationships, initialization and remaining pad behavior. Unresolved functions preclude a complete match. |
| `allocation.configurations` | Physical devices, independent channels, program offsets, target pins, initialization and timing conditions. |
| `allocation.direct_comparisons` | Direct logical waveform or address mismatches. A positive address observation covers the transactions used in the probe. |
| `product_qualification`, `physical_test` | Independent of resource availability. This command has no physical test record for a replacement design. |

The integration firmware samples GPIO0 and GPIO1, increments a separate 4-bit counter on each sampled falling edge, and toggles a third output every quantum. GPIO8–11 and GPIO12–15 expose all count bits. GPIO16 exposes the periodic output. The input histories and count words start at zero. With snapped BIO I/O the next Quantum publishes the preceding computation. A pulse entirely between sample instants can be missed. The program requires enough time to retire its iteration before the next Quantum.

The same listing produces discrete, MCU and mixed proposals. Read the configuration's `decision_scope`, `unassigned`, `conditions` and `qualification` together. A stricter host deadline can rule out an implementation on a chip that also has a faster implementation.

* The RP strobe implementation separates the PWM sample period from the PIO execution clock. It clocks the workers at 120 MHz. GP0 carries PWM0A and its input receiver stays enabled so every assigned PIO block can observe the strobe. After WAIT observes High, the input test takes one tick and publication takes one further tick. The user-visible periodic output uses another pin. The integer settings give sample rates `120000000 / (DIV × (TOP + 1))` Hz for DIV 1–255 and TOP+1 32–65,536. For a Quantum of Q integer BIO clocks, compatible host rates equal Q times these discrete rates. The host must retire the iteration in time. Countable events of one polarity are limited to one per two sampled levels. Synchronizer aperture, board delays, relative phase and reset remain separate.
* The earlier fixed five-instruction schedule is also reported. At a known 256 µs sample interval its input test to publication takes 51.2 µs. The new schedule takes 8.33 ns in the instruction model. With zero allowed delay neither implementation establishes pin-time compatibility.
* Shared clock and active-low clear permit packing eligible registers into octal packages. A flip-flop using its complementary output for feedback retains that output. For MCU/external mixes, follow the separate external wiring assignments. Each independent function assigned off-chip uses GP0 as the common positive-edge sample clock. Input levels must cover both observation apertures.

The fixed-function search packs channels in existing packages and starts new packages as needed. The output of the inverted sampling register or an external inverter can adapt an edge. Startup phase and the complete output sequence must still match. Oscillator settings use the component equation and integer resistance within the catalog range. Oscillator tolerance, reset distribution, PCB routing, hold margin, output enable during power-up and loading require board-specific validation. The standalone tool assumes initialized operation and a 3.3 V interface.

## Supported analysis

* Single-clock event relation with continuous output. Recover prefix, repeating output sequence, reset value and active edge. Check state closure and stability under held input. Two-wire event models can be probed with all 128 isolated read and write addresses.
* Single-sample Quantum loops. Use shared bit-vector transfers and reduced ordered BDD identities for carries, enables, prior sampled inputs, packed fields and shift chains. Preserve all exposed count taps and pre-update values. Counter width and the tapped output bit are separate. A contiguous autonomous phase counter of up to eight bits can yield fixed PWM waveforms. Shared phase is recorded. Hardware timer compare channels must agree on period and phase. The bit-function construction has a node budget.
* A periodic-window measurement exposes three nodes (timer, edge counter and storage). Separate edges record capture of the working sum and clear at expiry. A component assignment must implement this ordering.
* A saturating or wrapping sample counter and separate capture register can describe pulse width. Recognition checks increment, capture, clear priority and readout. The complete previous result can be recovered through byte-addressed outputs in the supported layout. For the 32+32-bit meter, the sampled CPU implementation covers all four byte selections, clear priority and saturation. CPU worst-case service time remains unqualified.
* `CONDITIONAL MATCH` supplies a specific design and operating contract. `PARTIAL MATCH` leaves identified functions, timing or startup obligations open. `NO MATCH` records a concrete mismatch within the modeled profile. `UNSUPPORTED` identifies missing implementation or analysis. Unconditional `MATCH` and `MATCH WITH ADAPTER` require all requested conditions to be established. The present tests qualify no replacement product for production.
* Enumerated discrete profiles support clock sources, sampling, output holding, inversion and binary counters. PIO profiles cover sampled counting, periodic output, fixed PWM, serial-in parallel readout, and bounded event sequences. AVR/STM timer channels share a counter when TOP and phase agree. Distinct waveforms may use distinct STM timers, with cross-timer launch requiring further verification. Additional catalog entries may provide manufacturer references and capacity information only.
* The fixed-function walk uses a 256-node budget and prioritizes requirements with fewer choices. Multi-block PIO placement tries shared programs before new ones and prunes symmetric layouts. It stops at the first feasible placement, or at 4,096 nodes. Inspect `truncated` and each `placement_truncated`. The mixed search considers one independent external function per cut. Arbitrary multi-MCU routing, runtime PWM reconfiguration, general FIFO and full register-compatible I²C replacement remain open.

## Extending and testing

| Change | Source and validation |
|---|---|
| Instruction encoding, register effects, control flow | Use the common decoder in `src/disassembly` and the existing semantic frontend or `src/word_updates`. The spec code consumes symbolic transitions. |
| Startup or event relation | `src/semantic_ssa/systemverilog/startup.rs`, `src/scheduler_recovery/startup.rs`, `src/production/mod.rs`. Share the event harness and recurrence probe in `src/deploy/behavior.rs`. |
| Word operation or recognition rule | `src/word_updates/gpio/sampled.rs` and `functions.rs` expose the transfer and BDD projection. Add a graph rule under `src/spec/recognition.rs` or `capture.rs`. Preserve initialization, OE and remaining behavior. |
| New component | Add a unique orderable family/profile to `technology/deployment/devices.json` with a manufacturer source, supply interval and applicable operating conditions. Supply `resource.model` or `pwm_timer` for a supported resource. Distinguish lanes per physical package from the modes one lane can perform. |
| Peripheral, clock or wiring model | Use `src/spec/search.rs` for bounded resource traversal, `allocation.rs` for chip channels/cascades and cross-chip cuts, `registers.rs` for shared control nets, and `timer.rs` for comparison channels. Check capacity, availability, register resolution, phase, initial state and shared connections. Maintain source attribution in the catalog. |
| PIO implementation | Extend `src/spec/pio.rs` for the five-clock frame or `strobe.rs` for sampled workers, placement and integer timebase settings. Update `pico.rs` for SDK initialization. Specify actual instructions, entry state, branch lengths, pins and synchronization. Assemble the emitted source with Pico SDK pioasm and exercise independently specified transitions and boundary conditions. |
| Reports | The terminal, offline HTML and JSON use the same analysis. Timings and pin limits come with a source or a condition. |

For integration verification, install GNU RISC-V binutils and the official Pico SDK 2.2.0 pioasm. Python 3 is used by the independent test harness.

```sh
cargo test --all-features --all-targets --locked
bash tests/spec/qualify.sh target/release/bio2rtl build/spec-variants "$(command -v pioasm)"
python3 tests/spec/legacy.py target/release/bio2rtl build/spec-event-check
```

The independent counter checker executes the actual assembler's instruction words across both input levels and all four-bit counts. It also checks timing of the periodic and PWM outputs. The finite reference witness in `tests/spec/replay.cpp` uses the pinned bio-sim RTL, snapped GPIO, two-stage input synchronization and a stated Quantum. These tests and BDD transition identities have different scopes. Arbitrary-time official-BIO-to-physical-component equivalence, minimum pad pulse width on a real board, and physical replacement tests remain open.


For the integration example, an additional SAT harness reads the actual allocated discrete wiring and compares the settled transition of both counters, the phase and all nine published bits. It also requires a counterexample after swapping two output bits. Run `python3 tests/spec/prove_bom.py build/spec-demo/report.json build/spec-discrete-proof "$(command -v yosys)"`. The ideal component truth tables assume initialized state, valid clocks and settled signals.

To replay the integration program on the official BIO RTL, use the pinned bio-sim checkout and the Verilated four-core wrapper built by the repository's reference flow. The ROM image is prepared from the same executable used by the recognizer. From the repository root, after running the variant suite:

```sh
out=build/spec-official
mkdir -p "$out"
riscv64-linux-gnu-objcopy -O binary -j .text build/spec-variants/parallel.elf "$out/program.bin"
target/release/bio2rtl prepare-imem tests/spec/parallel.dis --firmware "$out/program.bin" --core 0 --layout full-bank --out "$out/imem.bin"
CPLUS_INCLUDE_PATH="$PWD/build/bio-reference/upstream/sim" bash tests/timing/sampled_replay.sh tests/spec/replay.cpp ../bio-sim build/handshake/sram-oracle "$out" build/spec-variants/parallel/report.json
```

[Recorded function, allocation and verification results](BIO2SPEC_RESULTS.md)

## Reproduce the platform comparison

Run the qualification command above first. Its output contains the GNU-linked programs, report JSON/HTML, PIO source and instruction words. Install Yosys for the independent SAT harnesses. The standalone Rust CLI needs neither Python nor these test tools.

```sh
out=build/spec-variants
yosys_bin=$(command -v yosys)
python3 tests/spec/prove_bom.py "$out/parallel/report.json" build/proof-logic "$yosys_bin"
python3 tests/spec/prove_packages.py "$out/parallel/report.json" build/proof-packages "$yosys_bin"
python3 tests/spec/prove_cascade.py "$out" build/proof-cascade "$yosys_bin"
```

To view the recorded configuration with a 1 MHz BIO host clock and 256-cycle Quantum, extract the evidence and use the following commands. The measurement fixture requires the official Pico SDK 2.2.0, CMake, Ninja, a host C++ compiler and an Arm embedded GCC/newlib toolchain. Set `PICO_SDK_PATH` to your SDK checkout. The firmware uses the project's numerical host settings automatically. For a bare listing the bench explicitly selects the fastest modeled integer setting. That choice is a stress test.

```sh
mkdir -p build/platform-record
tar -xJf docs/baseline/bio2spec-platform-evidence.tar.xz -C build/platform-record
target/release/bio2rtl spec build/platform-record/hosts/exact/program.dis -o build/measured-period
bash tests/spec/pico/build.sh build/measured-period pico build/pico-fixture -DPICO_NO_PICOTOOL=1
bash tests/spec/pico/build.sh build/platform-record/variants/four pico2 build/pico2-fixture -DPICO_NO_PICOTOOL=1
```

For an optional board measurement use an exclusively owned Pico/Pico 2 with its normal 12 MHz crystal. Connect a logic analyzer and signal generator to a common GND. In the three-function RP design GP0 is a driven sample strobe. Drive only the two 3.3 V inputs GP1 and GP6. Observe GP2–5 and GP7–10 for the two counts (least significant bit first), GP11 for the periodic output. The four-counter fixture has a different pin map in its JSON. The sample strobe must have no external driver. If programming is intended, enter BOOTSEL and run `picotool load -x build/pico-fixture/measure.elf` for the first fixture. This writes the selected board's flash. [SDK and build tools](https://github.com/raspberrypi/pico-sdk/tree/2.2.0) · [picotool](https://github.com/raspberrypi/picotool)

For the 256 µs setup, apply known low/high sequences held well across each strobe. Count sampled falling edges modulo 16, observe simultaneous edges on the two channels and force a wrap. The output retains the previous sample's count and GP11 completes a period every 512 µs. Hold both inputs steady, restart input transitions and reset the board. Verify zero initial counts after initialization. Save the measured sample period, sample-to-pin delays, all nine output levels and relative skew with the signal source and instrument. Sweep input phase separately if measuring the capture aperture. Actual pad timing and replacement hardware results remain NOT_TESTED.


## Extend the sampled analysis

The shared single-Quantum extractor in `src/word_updates/gpio/sampled.rs` defines the boundary, initialization, direction and word updates. `functions.rs` builds canonical bit functions. On a bit-graph budget failure the report retains the validated word transfer. Alter BIO instruction semantics in the shared compiler. `src/spec/recognition.rs` checks carry, sample polarity/history, comparisons and phase against those functions. `capture.rs` recovers snapshot-before-clear and pulse-width behavior. New recognizers must preserve unclaimed outputs. `bus.rs` drives the existing recovered event simulator with finite register transactions.

`allocation.rs` groups only independent sampled counters with equivalent widths, taps, initial values, edge and clock/input conditions. `timer.rs` allocates compare channels using shared period and initial counter, then reuses the same algorithm for independently phased slices with synchronous enable. Device-specific routing lives in the deployment catalog. The PWM route on Pico covers GP0–15 for PWM0A–PWM7B. `strobe.rs` places workers, `cpu.rs` emits Boolean update cones, and `pico.rs` emits target initialization. HTML uses the same result as JSON. The C/RTL comparisons and board measurement instructions are in the [generality evaluation](../tests/spec/generality/README.md).

## Compiled update paths and parallel BIO projects

`bio2rtl spec firmware.dis --cpu-paths -o build/spec` additionally compiles the generated register transfer for the Cortex-M0+ and Cortex-M33. Install GNU Arm Embedded GCC and objdump for this optional step. The report links each object and listing to the source hash and compiler flags. Instruction-slot bounds describe paths through `bio_step`. The service loop, bus arbitration, instruction fetch, MMIO, interrupts, input synchronization and pad timing still require a bound before specifying a guaranteed sample rate.

For a multi-core program, run `bio2rtl spec path/to/launch.jsonc -o build/combined` **from the same directory as the official simulator launch**. Use the existing simulator command file and a numeric `.dis` alongside each loaded `.bin`. The CLI verifies every active image byte, reads one simultaneous start and retains the individual reports. The combined graph names the core owning each block, the shared GPIO, possible FIFO transfers and event accesses. A shared output suppresses combined wiring proposals. Joint boot, blocking/ordering and pad-write composition are open. Pre-start clock and I/O setup are recorded. Raw APB writes that could modify loaded RAM or start a core early, and files with multiple launch epochs, require a host timeline.

For the frozen recognition test, the two-board measurement firmware and the measured limits of selection, see the [recognition and component evaluation](BIO2SPEC_DECOMPOSITION.md).

### Integrated word and pin placement

The archived whole-board implementation used one selector, comparator and register packing plan. An old-state port has one storage owner. A word root identifies the combinational next value and can feed several consumers. The complete-board check resolves numbered pins, GPIO drivers, supplies, sample, reset and registered publication. A partial event-comparator assignment records its old-state input boundary and the event predicate it provides. See [the worked examples, limits and independent pin checks](https://github.com/doraneko94/bio2rtl/blob/a589dda2cb118433626e394c38cd777d5af87d1b/docs/research-questions/functional-mapping/reconstruction/whole/README.md).
