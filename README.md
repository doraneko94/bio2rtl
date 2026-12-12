# bio2rtl

[日本語](README_ja.md)

**Recover a hardware architecture from a Baochip BIO program.** bio2rtl reconstructs the program using FPGA logic or ASIC standard cells. bio2spec uses the same BIO semantics to identify functional circuits, their signals, and placements on commercial ICs or MCU peripherals.

## Two hands-on ports from the same machine code

Run shell commands from the bio2rtl repository root in Bash. Use a new output directory on each run. Both guides start with editable assembly. Build the CLI, the official APB simulator and the proof tools once. Install the RV32I-capable GNU binutils (`riscv64-linux-gnu-*`), Python 3, Rust, Verilator, C++, GNU Make, Yosys with SAT/ABC, nextpnr-ecp5, Project Trellis, openFPGALoader and Xschem for the stages you use. The standalone `spec` executable includes its parts catalog.

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
export BIO2RTL="$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")"
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
git clone https://github.com/baochip/bio-sim.git build/practical-bio-sim
export BIO_SIM="$PWD/build/practical-bio-sim"
git -C "$BIO_SIM" checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C "$BIO_SIM" build
pipx install git+https://github.com/baochip/bio-loader.git@a827a3c944c44c1b507e4eab55c76fc67871a8ca
bio-loader --help
```

For the ASIC stage, OpenSUSI-TR10 supplies Xschem and its PDK. In a general WSL installation with WSLg, install Xschem and obtain this revision. Set `PDK_ROOT` to your installed PDK when using OpenSUSI. [Setup](docs/SETUP.md)

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

Use bio-loader on the OS that owns the USB serial device. On Windows, select the COM port shown by the console build guide and pass the newly assembled binary (WSL can print its Windows path with `wslpath -w`). Each demo uses one loader-owned BIO core and FIFO0. The loader restores its saved image on boot. Disconnect the signal jumpers while changing demos, upload the new image and pads first, then power down for rewiring. Start the host GPIO commands only with the matching image, firmware and wiring in place. [Xous BIO loader](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs)

Both demos request a 50 kHz BIO Quantum (20 µs). The counter holds each input level for at least 10 ms (500 periods). The PDM TICK nominally holds each level for 500 µs (25 periods). Compare settled outputs after the same separated input events on all three targets. The FPGA sample intervals are 50 µs and 20.48 µs respectively, and the discrete ICs respond to pin edges. [Loader and simulator checks](docs/practical/README.md#bio-loader-50-khz)

### Demo 1: Counter with capture register

#### Step 1. Write and simulate a BIO program

COUNT increments on a falling edge, CAPTURE saves on a rising edge and high RESET clears both words. A coincident count and capture saves the incremented value. [BIO](examples/counter_capture_8bit/program.S)

```bash
NAME=counter_capture_8bit
D="examples/$NAME"
OUT="$PWD/build/walkthrough-$NAME"
mkdir -p "$OUT/assembly"
cp "$D/program.S" "$OUT/assembly/source.S"
${EDITOR:-vi} "$OUT/assembly/source.S"
python3 examples/assemble_bio.py "$OUT/assembly/source.S" "$BIO_SIM" "$OUT/assembly" | tee "$OUT/linked-check.json"
"$BIO2RTL" check "$OUT/assembly/program.dis" -c "$D/project.toml"
python3 examples/simulate_demo.py "$OUT/assembly/program.bin" "$D/sequence.csv" "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

The assembler uses GNU as/ld, the official bio-sim errata repair/checker and GNU objcopy/objdump. Inspect `program.elf`, `program.bin` and `program.dis` under `$OUT/assembly`. With the published source expect 160 bytes, zero remaining errata and 574 matching settled DATA/OE observations. The APB input and simulator log are in `$OUT/apb`.

#### Step 2. Run the program on Dabao

In PowerShell, follow the backup and two-file replacement commands for this demo. In the new Xous working copy run `cargo xtask dabao dabao-console`. Copy `target/riscv32imac-unknown-xous-elf/release/apps.uf2` to the `BAOCHIP` boot1 drive and reboot. In Bash, set `PORT` to the enumerated USB serial device (Windows example `COM7`). [Files, copy commands and recovery](examples/counter_capture_8bit/dabao-console/README.md) · [Board connections](examples/counter_capture_8bit/README.md)

```bash
PORT=/dev/ttyACM0
bio-loader --port "$PORT" --code "$OUT/assembly/program.bin" --quantum 50KHz \
  --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11 --console
```

```text
test counter init
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test counter close
```

Jumpers are 35→29 COUNT, 2→31 CAPTURE and 27→32 RESET. Use separate 2.2 kΩ resistors and LEDs on D0…D7 (physical 14, 12, 11, 10, 9, 7, 5, 4) to ground. Read the six settled LED words in order: `00, 00, 06, 06, 09, 00`.

#### Step 3. Migrate to an FPGA

The sample-equivalent core uses the established 25 MHz board wrapper with a 1,250-cycle sample interval. Inspect `$OUT/sample/core.sv`.

```bash
"$BIO2RTL" deploy "$OUT/assembly/program.dis" -c "$D/fpga/project.toml" -o "$OUT/sample"
```

```bash
mkdir -p "$OUT/fpga"
cp "$OUT/sample/core.sv" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' >synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json >route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
openFPGALoader -b ulx3s -m "$OUT/fpga/top.bit"
```

Connect Dabao 33 to J1-4 (ground) and split its signals to J1 pins 6/8/7 for COUNT/CAPTURE/RESET. LEDs 0–7 display the saved byte. Power the boards separately and repeat Step 2. Inspect utilization and routed Fmax in `route.json`.

#### Step 4. Migrate to dedicated commercial ICs

```bash
"$BIO2RTL" spec "$OUT/assembly/program.dis" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$OUT/wiring.md"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

Open `$OUT/spec/report.html` and `architecture.svg`. The wiring check should match 3 packages. Wire the purchased DIP parts at 3.3 V with 100 nF per package. Use separate LED outputs, a shared ground and independently powered boards. Apply inputs only to powered devices; allow data and carry paths to settle before sampling. [All DIP pins and actual parts](examples/counter_capture_8bit/wiring.md)

#### Step 5. Generate a dedicated ASIC schematic

Generate the timed ASIC independently of the FPGA wrapper. The GPIO3 functional reset and the core startup reset have distinct roles. The configured snapped divider is 1,250.

```bash
"$BIO2RTL" build "$OUT/assembly/program.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$OUT/assembly/program.dis" "$OUT/mapped" 1250 "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$OUT/assembly/program.dis" -c "$D/project.toml" --timing-evidence "$OUT/evidence" \
  --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

```bash
ls "$OUT/mapped/$NAME.structural.v" "$OUT/mapped/spice/${NAME}_core.spice"
python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(r["cells"], r["area_um2"], r["levels"])' "$OUT/timed/report.json"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/${NAME}_core.spice" "$OUT/mapped/xschem/${NAME}_core.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
```

Descend into a standard cell. The independent netlist comparison checks 1,901 terminals. The timed core includes input synchronizers, the divider, startup and registered pin publication. Full-chip pads and physical POR are outside these area totals. [Cell counts and proof](examples/counter_capture_8bit/asic/time-proof.json) · [Lower schematics and symbols](docs/practical/cells/)

### Demo 2: Serial-input pulse-density modulator

#### Step 1. Write and simulate a BIO program

Shift eight bits MSB first. LATCH copies the received word into LEVEL. At each TICK the accumulator registers both the low eight bits and the carry of `residue + LEVEL`. Active-low reset clears the residue and output. [BIO](examples/serial_pdm_8bit/program.S)

```bash
NAME=serial_pdm_8bit
D="examples/$NAME"
OUT="$PWD/build/walkthrough-$NAME"
mkdir -p "$OUT/assembly"
cp "$D/program.S" "$OUT/assembly/source.S"
${EDITOR:-vi} "$OUT/assembly/source.S"
python3 examples/assemble_bio.py "$OUT/assembly/source.S" "$BIO_SIM" "$OUT/assembly" | tee "$OUT/linked-check.json"
"$BIO2RTL" check "$OUT/assembly/program.dis" -c "$D/project.toml"
python3 examples/simulate_demo.py "$OUT/assembly/program.bin" "$D/vectors.json" "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

The assembler uses GNU as/ld, the official bio-sim errata repair/checker and GNU objcopy/objdump. Inspect `program.elf`, `program.bin` and `program.dis` under `$OUT/assembly`. With the published source expect 172 bytes, zero remaining errata and 286 matching settled DATA/OE observations. The APB input and simulator log are in `$OUT/apb`.

#### Step 2. Run the program on Dabao

In PowerShell, follow the backup and two-file replacement commands for this demo. In the new Xous working copy run `cargo xtask dabao dabao-console`. Copy `target/riscv32imac-unknown-xous-elf/release/apps.uf2` to the `BAOCHIP` boot1 drive and reboot. In Bash, set `PORT` to the enumerated USB serial device (Windows example `COM7`). [Files, copy commands and recovery](examples/serial_pdm_8bit/dabao-console/README.md) · [Board connections](examples/serial_pdm_8bit/README.md)

```bash
PORT=/dev/ttyACM0
bio-loader --port "$PORT" --code "$OUT/assembly/program.bin" --quantum 50KHz \
  --pads PB1,PB2,PB3,PB11,PB12,PC0 --console
```

```text
test serialpdm init
test serialpdm level 0
test serialpdm reset
test serialpdm start
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
test serialpdm stop
test serialpdm close
```

Dabao jumpers (host → BIO) are 35→29 DATA, 2→31 SHIFT_CLK, 34→32 LATCH, 5→27 RESET_n, 4→26 TICK. Connect pad 14 through 2.2 kΩ and a low-current LED to ground. Start periodic TICK only after shifting, latching and resetting. Observe 0%, 25%, 50%, 75%, 99.61% and 0% nominal on-times. Each command is interactive. The independent TICK worker targets 1 kHz; scheduling jitter and LED brightness require a board measurement.

#### Step 3. Migrate to an FPGA

Use the strict 25 MHz, Q=512 project. Map once to make the GPIO rules, then generate the independent retirement/peripheral evidence. Inspect the proof levels in `$OUT/timed/report.json` before synthesis.

```bash
"$BIO2RTL" build "$OUT/assembly/program.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$OUT/assembly/program.dis" "$OUT/mapped" 512 "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$OUT/assembly/program.dis" -c "$D/project.toml" --timing-evidence "$OUT/evidence" \
  --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

```bash
mkdir -p "$OUT/fpga"
cp "$OUT/timed/core.sv" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' >synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json >route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
openFPGALoader -b ulx3s -m "$OUT/fpga/top.bit"
```

Connect Dabao 33 to J1-4 (ground) and split its signals to J1 pins 6/8/7/10/9 in DATA/SHIFT/LATCH/RESET_n/TICK order. LED0 is active high. Power the boards separately and repeat Step 2. Inspect utilization and routed Fmax in `route.json`.

#### Step 4. Migrate to dedicated commercial ICs

```bash
"$BIO2RTL" spec "$OUT/assembly/program.dis" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$OUT/wiring.md"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

Open `$OUT/spec/report.html` and `architecture.svg`. The wiring check should match 5 packages. Wire the purchased DIP parts at 3.3 V with 100 nF per package. Use separate LED outputs, a shared ground and independently powered boards. Apply inputs only to powered devices; allow data and carry paths to settle before sampling. [All DIP pins and actual parts](examples/serial_pdm_8bit/wiring.md)

#### Step 5. Generate a dedicated ASIC schematic

Step 3 generated the strict mapped core from this listing. Inspect the structural Verilog, SPICE and Xschem outputs below.

```bash
ls "$OUT/mapped/$NAME.structural.v" "$OUT/mapped/spice/${NAME}_core.spice"
python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(r["cells"], r["area_um2"], r["levels"])' "$OUT/timed/report.json"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/${NAME}_core.spice" "$OUT/mapped/xschem/${NAME}_core.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
```

Descend into a standard cell. The independent netlist comparison checks 1,961 terminals. The timed core includes input synchronizers, the divider, startup and registered pin publication. Full-chip pads and physical POR are outside these area totals. [Cell counts and proof](examples/serial_pdm_8bit/asic/time-proof.json) · [Lower schematics and symbols](docs/practical/cells/)

### Results on the two published images

| Item | Counter with capture | Serial-input PDM |
|---|---|---|
| BIO bytes / GPIO in→out | 160 / 3→8 | 172 / 5→1 |
| Purchased packages | 3 · SN74HC393N, SN74HC273N, SN74HC04N | 5 · TC74HC595AP(F), 2× CD74HC283E, SN74HC273N, TC74HC175AP(F) |
| ULX3S COMB / FF / BRAM / DSP | 61 / 44 / 0 / 0 | 56 / 51 / 0 / 0 |
| Routed Fmax / operating clock | 216.92 / 25 MHz | 254.58 / 25 MHz |
| FPGA sample interval | 50 µs | 20.48 µs |
| TR-1um cells / area | 318 / 1,309,548.18 µm² | 333 / 1,318,280.88 µm² |
| Xschem | [318 cells](examples/counter_capture_8bit/asic/xschem/counter_capture_8bit_core.sch) | [333 cells](examples/serial_pdm_8bit/asic/xschem/serial_pdm_8bit_core.sch) |
| Logic and timing | 574 observations, L1–L3 PASS | 65,536 TICK, L1–L3 PASS |
| Dabao / ULX3S / DIP | NOT_TESTED | NOT_TESTED |

The two strict ASIC proofs assume the configured input synchronization, snap mode, period and standard divider restart. L4 remains UNKNOWN. The live-input loader was tested separately in the official APB simulator. Physical pulse capture, jitter and absolute breadboard timing require measurements. [Verification](docs/practical/verification.json) · [Bench tests](docs/practical/README.md)


The 3.3 V logic catalog prefers 74HC DIP packages. The counter/capture example includes numbered wiring for its three ICs. The independent acceptance suite compares twelve new BIOs on the selector, ULX3S and TR-1um. [Counter wiring](examples/counter_capture_8bit/README.md) · [Acceptance results](docs/acceptance-hc/README.md)

For the initialized sample contract, `deploy` writes portable RTL and an FPGA project, and `build` maps the same input to TR-1um. [Commands, example project and proof scope](docs/sample-deployment/README.md)

Three programs now have small, wired 74HC implementations under explicit input conditions: a 12-bit up/down counter, a 16-bit enabled counter and a parallel-load serializer. [Package wiring, generated reports and independent pin checks](docs/control-mapping/README.md)

For sampled counters, independent serial storage and history decisions, the selector can include the oscillator, reset supervisor and phase wiring within the nine-IC limit. The phase-source evaluation lists complete BOMs, numbered pins and the conditions for observing matching GPIO samples. [Autonomous circuits and evaluation](docs/phase-source/evaluation.md)

The strict sampled-I/O deployment checks the acquisition edge, per-branch retirement deadline and registered DATA/OE publication against pinned BIO RTL. Commands, initialization limits and measured deadlines are in the [timing guide](docs/io-timing/README.md).

## From an algorithm to a bench circuit

| BIO behavior | Recovered signal path | Hardware |
|---|---|---|
| One-bit pulse density proportional to a byte | Registered residue and carry from the same addition | [4 ICs, RTL and wiring](docs/performance/hardware/pulse_density_8bit/) |
| Accumulate sensor increments up to a ceiling | The carry selects the saturated value before storage | [5 ICs, RTL and wiring](docs/performance/hardware/saturating_integrator_8bit/) |
| Read a saved serial message while receiving its successor | Separate receive, commit and transmit storage | [2 ICs, RTL and wiring](docs/performance/hardware/serial_mailbox_8bit/) |

Try `bio2rtl spec examples/performance/pulse_density_8bit/program.dis`. Open `build/spec/report.html` for the functional diagram, package pins, MCU workload and operating conditions. [Machine code and independent vectors](examples/performance/) · [Bench instructions and performance](docs/performance/README.md) · [I²C clock scenarios](docs/performance/i2c/README.md) · [Report gallery](docs/performance/reports/)

### Choose the contract and implementation

Use `sample-equivalent` for registered results on the same input samples, `timing-equivalent` to check input capture and DATA/OE publication on the configured clock and Quantum, and `cycle-equivalent` for the supported per-clock contracts. `word_implementation = "shared"` selects an implementation with internal execution stages and a checked deadline. Power-on, loading and arbitrary initial state have a separate L4 verdict. [Project settings and timing evidence](docs/io-timing/README.md) · [Shared operators and startup](docs/shared-timing/README.md)

## Quick start for chip selection

```sh
git clone --single-branch --branch feat/bio2spec-resource-allocation https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
cargo build --release --locked --bin bio2rtl
target/release/bio2rtl spec tests/spec/parallel.dis
```

Open `build/spec/report.html` in a browser. The same selection data is in `build/spec/report.json`. Replace `tests/spec/parallel.dis` with your executable BIO disassembly, or use `-o DIR` to change the output. Building requires Rust and a host linker. The resulting executable includes the parts catalog and runs offline without Python, a vendor SDK, a cross-compiler or an EDA installation.

The first page shows the connected functional architecture. Open a block to inspect its control signals, word operations, initial values and prior-state publication. The report lists shared package pins and MCU resources, partial placements and throughput conditions. Download the same diagram as `architecture.svg`. Without an absolute source clock the frequency bands retain the exact timer-divider constraints.

![Periodic output and two independent counters](docs/chip-selection/parallel/architecture.svg)

The diagram shows a one-bit periodic generator and two four-bit falling-edge counters. One placement packs both counters into a dual SN74LV393A. A five-package configuration also uses two SN74LV273A registers, one SN74LVC1G74 and an LTC6900 oscillator. This sampled path uses LV parts with characterized 3.3 V timing. The variable-duty example uses a four-bit phase and a live comparison; the pulse-width example samples at 3,906.25 samples/s. [Diagrams, parts and MCU alternatives for four executable inputs](docs/chip-selection/README.md)

Unknown or partly decoded behavior is reported explicitly. For a complete sampled update the ordinary CLI estimates CPU work from its operations, native word width, data movement, GPIO layout and timer polling. An optional linked evaluation provides a separate instruction-path estimate. Use `--emit-models` to save the C, PIO and RTL evidence alongside the reports. Device timing, initialized logic, official-RTL startup comparison and bench observations have independent scopes. Six frozen inputs still disagree with the reference RTL at startup. Replacement hardware is **NOT_TESTED**. [Selection assumptions](docs/BIO2SPEC_SELECTION.md) · [Developer verification](docs/BIO2SPEC_PRODUCTION.md)

A six-bit minimum/maximum tracker illustrates the functional netlist. Two registers share a sample and a load signal. Each uses its own comparison and feedback. The report includes both cell equations and their named input ports. A second example binds Boolean control nets to discrete gate pins or an AVR configurable logic block. [Generated diagrams, reports and proof scope](docs/chip-selection/functional-mapping/README.md)

bio2spec compares the required state, pins, event rate and operations with cataloged specialist ICs and MCU resources. A matched subcircuit remains available when the complete design needs CPU or programmable logic. A single SN74HC175 reproduces the example divider’s initialized edge sequence. TCA9534 and MCP23008 offer GPIO expansion with changes to the host address, register access and initialization. MCU reports show live temporaries, implementation-specific RAM and the timing assumptions behind each estimate. [Selection reports and reproduction](docs/semiconductor-selection/README.md)

## What comes out?

Take a divide-by-four program with an input on BIO GPIO16 and an output on GPIO18. Each figure below comes from a run of that program.

### ASIC circuit

Structural Verilog, SPICE, Xschem schematics and a cell count. The figure shows one resettable flip-flop in the generated core. The core uses **12 TR-1um cells, 42,862.22 µm²**. Including reset and I/O support gives 16 cells, 51,526.06 µm².

![Detail of a resettable flip-flop in the generated TR-1um schematic](docs/figures/divider-tr1um.svg)

[View the complete 12-cell schematic](docs/figures/divider-tr1um-core.svg)

### FPGA circuit

Synthesizable SystemVerilog, a board wrapper, pin constraints and a bitstream. The ULX3S implementation uses **3 LUT4s and 3 flip-flops**. The figure shows the two pins in RTL simulation after reset. The owner also confirmed divider operation on a ULX3S driven by Dabao.

![Simulated TICK and OUT over four milliseconds, showing four input periods per output period](docs/figures/divider-rtl-trace.svg)

### Chip replacement assessment (experimental)

Offline HTML and JSON show the demand, device limit, result and source for each check. The divider needs **2 signal pins** and the ATtiny402 has **6 GPIOs**. Requiring **7** pins for the product rules out this part with the same BIO program.

![ATtiny402 six-pin capacity against the two-pin design and a seven-pin product requirement](docs/figures/divider-device-pins.svg)

The generated area and FPGA utilization describe these particular implementations. The production-chip selection results and their modeled limits are available separately above. [Divider results](docs/release-candidate/divider/report.json) · [I²C expander results](docs/release-candidate/i2c/report.json)

## Choose the WSL environment

| Demo | Environment on Windows |
|---|---|
| [**ASIC with TR-1um**](#demo-asic) | The ISHI-kai OpenSUSI-TR10 WSL image supplies the matching PDK, Xschem libraries and EDA tools. For regular WSL see the PDK setup above. |
| [**FPGA on ULX3S**](#demo-fpga) | A **regular Ubuntu 24.04 WSL** installation with Rust, Verilator and the ECP5 tools is sufficient. |
| [**Chip replacement assessment**](#demo-bio2spec) | A **regular Ubuntu WSL** installation with Git, a C linker and Rust is sufficient. You can start here without an FPGA board or FPGA tools. |

For TR-1um, download **Image for WSL version of OpenSUSI-TR10 (Tokai Rika)**. Extract it to its permanent location. From PowerShell in the directory containing the extracted `ext4.vhdx`, register it once and start the distribution. If it is already registered, use its existing name and login. [ISHI-kai image and login instructions](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image)

```powershell
wsl --import-in-place bio2rtl-tr1um .\ext4.vhdx
wsl -d bio2rtl-tr1um
```

For FPGA or chip selection, open your Ubuntu WSL terminal. On a new Windows installation, run `wsl --install -d Ubuntu-24.04` from Administrator PowerShell and complete Ubuntu's initial setup. [Microsoft WSL installation guide](https://learn.microsoft.com/en-us/windows/wsl/install)

In the distribution you selected, build the same Rust CLI. Run the rustup installer if stable Rust is missing. The recorded builds used Rust 1.100.1. Run the demos below **from the repository root**, with fresh output directories. The executable listings and configurations for both designs are included.

```bash
sudo apt update
sudo apt install -y git curl build-essential
if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  . "$HOME/.cargo/env"
fi

git clone --single-branch --branch feat/bio2spec-resource-allocation https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
cargo build --release --locked --bin bio2rtl
```

<a id="demo-asic"></a>

## Additional example 1 · Generate a TR-1um ASIC circuit

In the **ISHI-kai image**, check the divider listing against the decoded machine code and build the dedicated circuit.

```bash
target/release/bio2rtl check examples/clock_divider_by4/clock_divider_by4.dis
target/release/bio2rtl build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/readme-asic
ls build/readme-asic/{clock_divider_by4.structural.v,spice/clock_divider_by4_core.spice,xschem/clock_divider_by4_fullchip.sch}
```

Open the full-chip schematic to see the core, power-on reset and output driver. The two conditional links below support images in which the installed symbol directories use the older IP62 names. They are local to this generated project.

```bash
(
  cd build/readme-asic/xschem
  root="${PDK_ROOT:-$HOME/pdk}"
  if [ -d "$root/libs.tech/xschem" ]; then lib="$root/libs.tech/xschem"; else lib="$root/${PDK:-TR-1um}/libs.tech/xschem"; fi
  if [ -d "$lib/IP62_5_stdcell" ] && [ ! -e "$lib/TR-1um_5_stdcell" ] && [ ! -e TR-1um_5_stdcell ]; then ln -s "$lib/IP62_5_stdcell" TR-1um_5_stdcell; fi
  if [ -d "$lib/IP62LIB" ] && [ ! -e "$lib/TR-1umLIB" ] && [ ! -e TR-1umLIB ]; then ln -s "$lib/IP62LIB" TR-1umLIB; fi
  xschem --rcfile xschemrc.bio2rtl clock_divider_by4_fullchip.sch
)
```

The netlist and schematic are design outputs. ASIC fabrication and silicon measurements are pending. To compile fresh input from C with the official bio-sim toolchain, follow the TR-1um setup instructions. [C toolchain setup](docs/SETUP.md) · [Schematic outputs](docs/XSCHEM_OUTPUTS.md) · [TR-1um PDK](https://github.com/OpenSUSI/TR-1um)

<a id="demo-fpga"></a>

## Additional example 2 · Build the ULX3S bitstreams

In **regular Ubuntu WSL**, install the FPGA tools. The reproduction run used Verilator 5.020 and the pinned YoWASP packages below. The Python environment runs these external tools. The Rust compiler uses its bundled logic data and needs no local TR-1um PDK for this demo. [Verilator installation and tagged builds](https://verilator.org/guide/latest/install.html) · [YoWASP ECP5 tools](https://pypi.org/project/yowasp-nextpnr-ecp5/)

```bash
sudo apt install -y verilator python3-venv
verilator --version
python3 -m venv build/fpga-tools
. build/fpga-tools/bin/activate
python -m pip install 'yowasp-yosys==0.71.0.0.post1285' 'yowasp-nextpnr-ecp5==0.11.1.0.post826' 'yowasp-runtime==1.96' 'wasmtime==47.0.1'
export YOSYS=yowasp-yosys NEXTPNR_ECP5=yowasp-nextpnr-ecp5 ECPPACK=yowasp-ecppack
export BIO2RTL_PROOF_YOSYS=yowasp-yosys VERILATOR=verilator

tools/reproduce_fpga.sh "$PWD/build/readme-fpga" ulx3s-85
python3 tests/deploy/verify_reproduction.py build/readme-fpga
```

This runs the normal CLI on the divider and the two-bit I²C GPIO expander. It simulates their pins, runs the divider event proof, synthesizes, places and routes for **LFE5U-85F-6BG381C**, and packs both bitstreams. The checker compares the hashes, resources, timing and proof scope with the recorded runs.

| Under `build/readme-fpga/` | Clock Divider | I²C GPIO Expander |
|---|---|---|
| Vendor-independent functional RTL | `divider/core.sv` | `i2c/core.sv` |
| Board image | `divider/ulx3s-85/top.bit` | `i2c/ulx3s-85/top.bit` |
| Synthesis use | 3 LUT4, 3 FF, 0 BRAM | 165 LUT4, 49 FF, 0 BRAM |
| Hardware observation in the report | Owner confirmed function with Dabao. Flashed hash and numerical measurements were not reported. | **NOT_TESTED** |
| Offline report | `divider-report/report.html` | `i2c-report/report.html` |

The board subdirectory also contains `top.sv`, `pins.lpf`, `stages.tsv` and `route.json`. Another FPGA needs its own wrapper, I/O buffers, pin and clock constraints, electrical settings and target verification.

<details>
<summary>Optional bench test with Dabao and ULX3S</summary>

Use the FTDI USB port on ULX3S. Check the 85K marking on U1 and the PCB revision. The connections below apply to revisions 3.0.8 and 3.1.8. J1 pin 1 has a square pad. Change wiring with power off, power each board from its own USB port, use common ground and confirm 3.3 V I/O before connecting signals. Leave supply rails separate. Run openFPGALoader 1.2.0 on the computer with USB access. To use a Windows installation from WSL, pass the bitstream path converted by `wslpath -w`. [Programmer](https://trabucayre.github.io/openFPGALoader/guide/install.html) · [ULX3S schematics](https://github.com/emard/ulx3s) · [Dabao pinout](https://baochip.github.io/dabao/pinout/)

| Signal | Dabao or probe | ULX3S |
|---|---|---|
| GND | Pin 33 | J1-4 |
| TICK / SCL | Divider pin 34 (PB4) / I²C master pin 27 (PB11) | J1-6 (B11) |
| OUT / SDA | Divider OUT to high-impedance probe / I²C master pin 26 (PB12) | J1-8 (A10) |
| RESET | 10 kΩ to ground, momentary switch to ULX3S 3.3 V | J1-7 (A11), active high |
| GPIO0 / GPIO1 | Probe or weak pulls for input tests | J1-10 (A9) / J1-12 (B9) |

With signal jumpers open, detect the device and program SRAM. Use the bitstream for the circuit currently under test.

```bash
openFPGALoader -b ulx3s --detect
openFPGALoader -b ulx3s -m build/readme-fpga/divider/ulx3s-85/top.bit
```

**Divider.** Use the Dabao firmware providing `test clock start` and `test clock stop`. Connect to its run-mode port with `bio-loader --port PORT --console`. Stop the source, connect PB4 to TICK, assert and release RESET, then start the clock. Count 16 input periods over four output periods. With a measured 2 Hz input, expect 0.5 Hz output and 50% steady-state duty. Stop and verify that OUT holds, restart, then stop and reset again. The divider can reset with TICK stopped. [bio-loader](https://github.com/baochip/bio-loader)

To check the original program on Dabao alone, power down, disconnect the FPGA, connect PB4 (pin 34) to PC0 (pin 14) and move the output probe to PC2 (pin 11). Load the divider binary with the following command, substituting the actual serial port for `PORT`. Use the same console clock and period-count test.

```bash
bio-loader --port PORT --code build/readme-fpga/divider/program.bin --quantum 1MHz --pads PC0,PC2 --console
```

**Expander.** Power down and change the wiring. Disconnect the local BIO slave from both master lines. Use a pull-up on each bus line to 3.3 V (4.7 kΩ is a starting point for short wires). With the bus jumpers open, program SRAM, then connect the bus and reset with the 25 MHz board clock running.

```bash
openFPGALoader -b ulx3s -m build/readme-fpga/i2c/ulx3s-85/top.bit
```

In the BaoProbe expander test application, `id` should return `0x20`. Run `dir 0`, `out 2`, `out`, `in` and expect readback `0x02` with unloaded outputs. `test` cycles through 0, 1, 2, 3, 0. Use a bus analyzer to check address `0x42`, repeated START, ACK and final NACK. The master is configured for 400 kHz. The two Dabao test applications are separate from the FPGA build. Record the actual flashed hash, conditions and measurements when available. [BaoProbe](https://github.com/J-IMPACT/baoprobe) · [Hardware observation format and report-only import](tests/deploy/hardware)

To attach an observation without rebuilding, copy the appropriate record, enter the measurements, and run the following command with that record and a new output directory.

```bash
target/release/bio2rtl report-hardware build/readme-fpga/divider \
  --record tests/deploy/hardware/divider.json -o build/readme-observed
```

</details>

<a id="demo-bio2spec"></a>

## Additional example 3 · Screen replacement chips with bio2spec (experimental)

The standalone demo starts with a linked BIO program containing one periodic output and two independent counters. No external EDA tools or project file are required. In this development checkout run

```bash
target/release/bio2rtl spec tests/spec/parallel.dis -o build/spec-demo
```

Open `build/spec-demo/report.html`. Its JSON companion identifies the recovered periodic output and two independent 4-bit counters. The same BIO yields a five-chip discrete design, an RP2040 or RP2350A using PWM0A and three PIO state machines, and mixed MCU/discrete designs. With a known host clock the report checks the actual Quantum period. With a bare listing it gives the integer divider and period settings that work. The report links to PIO and Pico SDK code. Static waveforms can use synchronously started PWM slices. Sampled finite-state logic with fixed-direction pins can also produce CPU code with an unverified service deadline. [C programs, independent evaluation and board tests](tests/spec/generality/README.md) Physical qualification remains open. [Allocation guide](docs/BIO2SPEC_ALLOCATION.md) · [Test results and timing comparison](docs/BIO2SPEC_RESULTS.md)

The selection report also shows partial register, shift and timer assignments, and how much data each CPU/PIO design transfers per update. In the serial example, packing each request cuts accelerator traffic from 48 to 24 bytes. The full CPU design needs zero accelerator transfers. [Part selection, timing evidence and reproduction](docs/BIO2SPEC_COVER.md)

Normal selection and optional binary timing analysis share the same physical resources and timing models. [Selection models](docs/BIO2SPEC_SELECTION.md) · [Developer performance tools](docs/BIO2SPEC_PRODUCTION.md)

For sampled programs, the report also exposes connected storage, muxes, comparisons and arithmetic. It can assign selected register and counter updates to PIO and leave the remaining operations in C. A six-bit falling-edge capture in the independent evaluation runs on PWM and one PIO state machine after startup. [Circuit extraction, measured results and reproduction](docs/BIO2SPEC_CIRCUITS.md)

The following `deploy` example shows the existing product-requirements assessment.

In **regular Ubuntu WSL**, run the Rust CLI alone. Open the resulting `build/readme-spec/report.html` locally. The corresponding JSON exposes the same criteria under `candidates[].comparisons`. The first table has one row per chip. Column headers give the required values. Each cell shows the chip specification and its result (✓ fits, × conflict, ? unknown).

```bash
target/release/bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  -o build/readme-spec
printf '%s\n' '{"source":"Product connector","min_signal_pins":7}' > build/divider-7-pins.json
target/release/bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --requirements build/divider-7-pins.json -o build/readme-spec-7
target/release/bio2rtl deploy examples/i2c_gpio_2bit/i2c-gpio-hw.dis \
  --requirements technology/deployment/io-3v3-400khz.json -o build/readme-spec-i2c
```

Run the same commands without `--requirements` to discover the same behavior. That file supplies optional external limits such as a bus rate or reserved pins. The executable and pin bindings supply the behavior. A file containing `function` or `properties` is rejected.

| BIO observation | Catalog comparison | Result |
|---|---|---|
| Divider output after rising edges repeats `1001`, high for 2 of 4 periods | SN74HC393 offers ÷4 on falling edges, with sequence `0110` after reset | Excluded for direct substitution. A program using the latter edge and phase screened as a logical candidate in the regression test. |
| Serial pattern outputs `110` and then stays high; a separate three-edge latch outputs `00` and then stays high | Neither repeats the waveform of a SN74HC393 output | Both excluded. File and project names play no role. |
| The I²C model acknowledges only `0x42` for both reads and writes across all 128 addresses | TCA9534 and MCP23008 accept `0x20–0x27` | Both excluded for a direct swap. The scan establishes the observed address response; register compatibility and physical timing remain open. |
| Divider has 2 signal pins; RP2350A has 30 GPIOs | Pin count fits. The archived deployment report has no RP2350A implementation evidence | **Needs data**. A 7-pin requirement also exceeds the ATtiny402’s 6 GPIOs. |

For a single input and continuously driven output, bio2spec checks that the full event-model state repeats and stays fixed when the input is held. It reports the reset value, active edge, initial output sequence and repeating sequence. A two-wire interface with open-drain data can be probed for I²C address responses. Other behaviors can remain uncharacterized. The standalone command also recovers 0x20, 0x21, 0x41 and 0x43 from modified machine programs that stopped in the circuit mapper. It also probes selectors 0–3, reset bytes, write acknowledgement, repeated START reads and externally driven input levels. The tool reports observed register differences. Full protocol equivalence is open. A logical match screens a part for investigation. `Qualified` requires evidence bound to the same design and requirements covering function, pad timing, electrical conditions and hardware. [Device profiles and sources](technology/deployment/devices.json) · [Selection code](src/deploy/selection.rs) · [RP2350 datasheet](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf)

## Verification and further use

The divider's portable RTL passed the event proof. The archived BIO comparison uses a projected reference model after initialization, one 1 MHz core, two-stage GPIO synchronization, no later host traffic and input High and Low times of at least 128 µs. The projection is only partially justified against the full RTL. The separate startup comparison failed. For I²C, pin simulations exercise ACK, SDA release and bus timing. Arbitrary-duration equivalence to official BIO and the board test are pending. Formal equivalence after FPGA routing, physical pin speed limits and ASIC silicon timing are also unverified. Wide-program startup (L4) remains `UNKNOWN` and some BIO instructions lack the required proof. [Proof scopes and hashes](docs/release-candidate/qualification.json) · [Verification guide](docs/VERIFICATION.md)

For your own program, place its executable listing beside a project TOML, declare its external GPIOs and event or time source, then use the same commands. In the ISHI-kai image, `make release-regression` checks the five bundled event designs. Rust tests run with `cargo test --all-features --all-targets --locked`. [Project settings](docs/TOML.md) · [CLI](docs/CLI.md) · [Examples](examples) · [Apache-2.0 license](LICENSE)

The optional `spec --cpu-paths` command measures instruction paths in compiled target objects. A simulator launch file can also be used to inspect multiple loaded cores. The [evaluation and reproduction guide](docs/BIO2SPEC_DECOMPOSITION.md) distinguishes recovered functions, proposed chip wiring, sampled software behavior and unverified deadlines.

Large sampled programs can use a shared word datapath within a declared sample period. The 3,940-byte mixer uses 1,168 ECP5 COMB and 182 FF at a post-route estimate of 83.73 MHz. [Project settings, measured results and proof scope](docs/word-scheduling/README.md)
