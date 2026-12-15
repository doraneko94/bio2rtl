# Regenerate reports and circuits from BIO machine code

[Hardware walkthrough](../README.md) · [日本語](REBUILD_ja.md) · [Files](#files) · [Portable RTL](#portable-rtl) · [Timing settings](#project-settings) · [Reproduction tests](#rebuild)

This guide reproduces the checks for the bundled assembly programs. Their machine code differs from the C builds in the README. Keep the inputs, validation data and output directories for each build separate.

<a id="files"></a>

## Inputs and outputs

Run the commands at the root of the WSL checkout. Files under `examples/` ship with the demos. Commands write new files under `build/`. The table shows default paths when you omit `-o`.

| Purpose | Counter | Serial PDM |
|---|---|---|
| Input to `spec` and `deploy` | [examples/counter_capture_8bit/counter.dis](../examples/counter_capture_8bit/counter.dis) | [examples/serial_pdm_8bit/serial_pdm.dis](../examples/serial_pdm_8bit/serial_pdm.dis) |
| `spec` analysis report | `build/counter/spec/report.html` | `build/serial_pdm/spec/report.html` |
| `deploy` circuit description | `build/counter/deploy/core.sv` | `build/serial_pdm/deploy/core.sv` |
| BIO machine code extracted by `deploy` | `build/counter/deploy/program.bin` | `build/serial_pdm/deploy/program.bin` |
| `deploy` GPIO assignments, settings and verification results | `build/counter/deploy/report.json` | `build/serial_pdm/deploy/report.json` |
| Included binary to send to Dabao | `examples/counter_capture_8bit/program.bin` (160 bytes) | `examples/serial_pdm_8bit/program.bin` (172 bytes) |
| ULX3S bitstream built from assembly | `examples/counter_capture_8bit/fpga/top.bit` | `examples/serial_pdm_8bit/fpga/top.bit` |

Each named listing is byte-identical to its demo’s `program.dis`. The different names keep default output paths separate. If you change the assembly, use the fresh `program.dis` and `program.bin` from [reassembly](#sim).

> **Repeat runs** Both `spec` and `deploy` protect existing files. If the destination contains files, append `-o build/counter/spec-2` or another new or empty directory to the command.

To start from C, build your `main.c` with bio-sim and pass its generated `.dis` to `bio2rtl spec`. The counter reproduces the 3-IC design and the serial PDM reproduces the 5-IC design, including their numbered pin connections. The reproduction tests below use the published assembly images. [C sources and commands](../examples/BIO_SIM_SOURCES.md)

<a id="build-cli"></a>

## Build bio2rtl in WSL

In WSL Bash, run `cd ~` and [clone the submission](../README.md#get-files), or enter the root of your existing checkout. [Prepare Rust, Cargo and a C linker](SETUP_en.md#rust). Standard Ubuntu on WSL is sufficient for analysis and portable RTL. We recommend ISHI-kai WSL if you plan to generate TR-1um circuits.

```bash
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
```

Keep this Bash session open. The `spec` and `deploy` commands run independently. Use the line for your demo in each block you need.

<a id="report"></a>

## Generate and read the part selection report

```bash
"$BIO2RTL" spec examples/counter_capture_8bit/counter.dis
"$BIO2RTL" spec examples/serial_pdm_8bit/serial_pdm.dis
```

In WSL Bash, run `(cd build && explorer.exe .)`. Open `counter/spec/report.html` or `serial_pdm/spec/report.html` in Windows. Each `spec/` directory also contains the functional diagram `architecture.svg` and analysis data `report.json`.

Start with **Summary**. Check the functions and GPIO counts. The counter has three inputs and eight outputs. PDM has five inputs and one output. Next, check the conditions for each candidate.

1. In **Functional architecture**, select a function ID such as F1 to locate it in the diagram and table. Trace the count from F1 to F2 or follow the feedback path from the PDM adder to its input.
2. Open **Discrete IC solutions** and inspect the first whole-circuit candidate. The counter uses three packages and the PDM uses five. Expand **Physical wiring diagram** for the numbered terminals. Partial implementations have their own list.
3. In **Microcontroller solutions**, **Required sampling rate** starts blank for both demos. For the PDM example, enter `50` and select `kHz`. The RP2040 and RP2350A meet this rate in the throughput model. Expand a device and check **GPIO assignment**. The Pico GP number and physical package pin appear in separate columns.
4. Under **Verification and limitations → Unresolved behavior**, check which operations the analysis could not account for. Even when the list is empty, board timing and electrical limits still require testing.

Preview the [PDM functions and pins](report-design/corrections/after/pdm-1366-functions.webp), [MCU comparison](report-design/corrections/after/pdm-1280-mcu.webp) or [counter GPIO assignments](report-design/corrections/after/counter-1366-pins.webp) directly on GitHub.

<a id="portable-rtl"></a>

## Generate portable RTL

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/counter.dis
"$BIO2RTL" deploy examples/serial_pdm_8bit/serial_pdm.dis
```

Both commands generate a `sample-equivalent` core with an external sample enable. After reset, on each rising edge of `clk` with `sample_enable` high, the core reads the synchronized `sampled_gpio` inputs and publishes the previous result on `pad_data` (output levels) and `pad_oe` (output enables). The surrounding circuit sets the sample interval.

### Which core fits each ULX3S design

- **Counter.** The assembly listing above produces `build/counter/deploy/core.sv` matching the [included core](../examples/counter_capture_8bit/fpga/core.sv). The C and assembly builds share [top.sv](../examples/counter_capture_8bit/fpga/top.sv) and [pins.lpf](../examples/counter_capture_8bit/fpga/pins.lpf). Both sample every 50 µs and drive external LEDs on J1 pads 11 through 18.
- **PDM.** [top.sv](../examples/serial_pdm_8bit/fpga/top.sv) expects a core with internal synchronization and clock division. Use the [included core](../examples/serial_pdm_8bit/fpga/core.sv) or the [timing-checked core from stage 2](#timed). The portable RTL above does not match this interface.

After `deploy`, [synthesize, place and route](#bitstream) the design to produce `top.bit` for the ULX3S.

<a id="project-settings"></a>

## Use your own BIO program

**WSL Bash.** [Install the CLI](SETUP_en.md#install-cli) and disassemble the linked program, keeping the machine bytes alongside the instructions. For example, run `bio2rtl spec sensor.dis` and open `build/sensor/spec/report.html`. Check **Verification and limitations → Unresolved behavior** for operations the analysis could not resolve.

### When to supply a project file

- **Inspect a program or generate portable RTL.** You can run `spec` with just a `.dis` file. If BIO samples GPIO on a periodic interval (a Quantum) and the compiler can extract one update per interval, `bio2rtl deploy sensor.dis` can also generate portable RTL. It recovers GPIO numbers and directions from the machine code. Signals have names such as `GPIO1` by default. Rename individual signals in the optional `[pins]` table in the [project file](TOML.md).
- **Specify timing.** The host sets the reference clock and divider. Use `check` to validate the configuration and `build` to map the circuit to TR-1um. A timing-equivalent `deploy` also requires [independent evidence supplied with `--timing-evidence`](#timed).
- **Use an external signal as a clock or select special I/O cells.** Describe the wiring and operating conditions in the [detailed TOML format](TOML.md).

The [counter’s project.toml](../examples/counter_capture_8bit/project.toml) has three settings.

```toml
mode = "timing-equivalent"
clock_hz = 25000000
divider = 1250
```

This `mode` requests verification of input and output timing. Divide the reference frequency (`clock_hz`) by `divider` to get the sampling rate. The counter uses 25 MHz ÷ 1,250 for 20 kHz (every 50 µs). [Serial PDM](../examples/serial_pdm_8bit/project.toml) uses 25 MHz ÷ 512 for about 48.83 kHz (every 20.48 µs).

Select `project.toml` with `-c project.toml`. Without `-c`, the CLI looks for `bio2rtl.toml` beside the listing and then in the working directory. The bundled `project.toml` files apply only when selected explicitly.

<a id="rebuild"></a>

## Rebuild from source

Skip this section when testing the included files on hardware. For a rebuild, [add tools for the stages you need](SETUP_en.md#tools) and start at the repository root in WSL.

- **Stage 1 alone** works on standard Ubuntu WSL for simulation and reassembly.
- **Stage 2 uses `bio2rtl build`.** If you plan to reach that stage, we recommend using the ISHI-kai distribution from stage 1. After stage 2, go to stage 3 for the FPGA or straight to stage 4 for Xschem.

**Keep the same WSL Bash session open** so variables such as `$OUT` carry over between stages. Stop at the first error.

<a id="sim"></a>

### 1. Check the included binary in the official simulator on WSL

**WSL Bash.** [Build bio2rtl](#build-cli) and [prepare the simulation tools](SETUP_en.md#tools). Fetch and build [bio-sim](https://github.com/baochip/bio-sim) once.

```bash
git clone https://github.com/baochip/bio-sim.git build/practical-bio-sim
git -C build/practical-bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C build/practical-bio-sim build
```

**Run only the block for your demo.** It selects the listing, test vectors and divider for the timing proof.

**Counter**

```bash
NAME=counter_capture_8bit
LISTING=counter.dis
VECTORS=sequence.csv
Q=1250
```

**Serial PDM**

```bash
NAME=serial_pdm_8bit
LISTING=serial_pdm.dis
VECTORS=vectors.json
Q=512
```

**Continue here for either demo.** Each run gets a fresh `OUT` directory. The `check` command reads the configuration for stage 2. This simulation uses 25 MHz divided by 500 for both demos to match the Dabao upload settings. Stage 2 uses the value of `Q`.

```bash
export BIO_SIM="$PWD/build/practical-bio-sim"
export BIO2RTL="$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")"
D="examples/$NAME"
mkdir -p build
OUT="$(mktemp -d "$PWD/build/$NAME.XXXXXX")"
echo "$OUT"
INPUT="$D"
"$BIO2RTL" check "$INPUT/$LISTING" -c "$D/project.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

Look for `CONFIG PASS` followed by `574 settled DATA/OE observations matched` for the counter or `286 settled DATA/OE observations matched` for PDM. These checks compare both output levels (DATA) and output enables (OE). See `$OUT/apb/official.log`. **If you are using the included files, continue to stage 2.**

**To reassemble the program in WSL**, add GNU binutils with RV32I support (Ubuntu package `binutils-riscv64-linux-gnu`) and run the following commands.

```bash
INPUT="$OUT/assembly"
LISTING=program.dis
python3 examples/assemble_bio.py "$D/program.S" "$BIO_SIM" "$INPUT"
cmp "$D/program.bin" "$INPUT/program.bin"
```

For an unchanged program, `linked_errors` should be empty and `cmp` should exit silently. Run the following checks on the new `program.dis` and `program.bin`. Subsequent stages will use the new files as well. If you change the program, review the expected outputs and pin assignments.

```bash
"$BIO2RTL" check "$INPUT/$LISTING" -c "$D/project.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb-reassembled" --divider 500 --quantum-hz 50000
```

**To test the reassembled program on Dabao**, first confirm that `cmp` found no differences. In WSL, run `cp "$INPUT/program.bin" /mnt/c/bio-demo/demo-program.bin`. In Windows PowerShell, switch to `C:\bio-demo`. In the upload command for [the counter](../README.md#bio-upload) or [PDM](../examples/serial_pdm_8bit/README.md#pdm-test), change only the `--code` argument to `.\demo-program.bin`.

<a id="timed"></a>

### 2. Check the IC wiring and generate a TR-1um circuit and timing-checked RTL on WSL

**WSL Bash (ISHI-kai recommended).** Keep the variables from stage 1. The wiring check should print `3 packages matched` or `5 packages matched`.

```bash
"$BIO2RTL" spec "$INPUT/$LISTING" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

Install [Yosys with SAT and ABC, Verilator, Make and a C++ compiler](SETUP_en.md#tools). For the TR-1um mapping step, use Ubuntu 24.04’s Yosys 0.33 (`/usr/bin/yosys`) with `bio2rtl build`. The proof tools produce evidence of instruction execution and GPIO behavior from the official BIO RTL. The `deploy` command checks input sampling and output timing against that evidence and the [demo’s timing settings](#project-settings).

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  "$BIO2RTL" build "$INPUT/$LISTING" -c "$D/project.toml" --build-dir "$OUT/mapped"
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$INPUT/$LISTING" "$OUT/mapped" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$INPUT/$LISTING" -c "$D/project.toml" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

Inspect `$OUT/timed/core.sv` and the `levels` field in `$OUT/timed/report.json`. Both assembly demos should report PASS for L1–L3 and UNKNOWN for L4. Structural Verilog, SPICE and Xschem files are under `$OUT/mapped`.

<a id="bitstream"></a>

### 3. Build a ULX3S bitstream on WSL

**WSL Bash (same session as stage 2).** Continue from stage 2 with [nextpnr-ecp5 and Project Trellis ecppack](SETUP_en.md#tools). The counter board wrapper handles input synchronization and clock division. **For the counter only**, generate the matching core.

```bash
"$BIO2RTL" deploy "$INPUT/$LISTING" -o "$OUT/sample"
CORE="$OUT/sample/core.sv"
```

**For PDM**, the core from stage 2 already includes synchronization and clock division.

```bash
CORE="$OUT/timed/core.sv"
```

Run the following commands for either demo. `$D/fpga/top.sv` connects the core to the board signals and `$D/fpga/pins.lpf` assigns the physical FPGA pins. Serial PDM drives onboard LED0 (B2).

```bash
mkdir -p "$OUT/fpga"
cp "$CORE" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' > synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json --write routed.json > route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
sha256sum "$OUT/fpga/top.bit" "$D/fpga/top.bit"
```

Read resource use and the post-route clock estimate in `route.json`. The `routed.json` file contains the placed and routed design for the [counter’s 12-pin check](../examples/counter_capture_8bit/README.md#check-pins). Record the tool versions and hashes.

**To test the new bitstream**, run `cp "$OUT/fpga/top.bit" /mnt/c/bio-demo/demo-top.bit` in WSL. Connect the FTDI USB port on the ULX3S. Start the OSS CAD Suite Command Prompt from Windows PowerShell.

```powershell
C:\Tools\oss-cad-suite\start.bat
```

Program the board in the Command Prompt that opens.

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\demo-top.bit
```

<a id="schematic"></a>

### 4. Open the TR-1um schematic in Xschem on ISHI-kai WSL and check its connections

**Use the WSL Bash session from stage 2.** [Check Xschem and the TR-1um PDK](SETUP_en.md#pdk). The generated circuit name comes from the input listing’s filename.

**Continue in WSL Bash.** Compare the SPICE netlist exported by Xschem with the one produced by bio2rtl, then open the schematic.

```bash
CORE_NAME="${LISTING%.dis}_core"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/$CORE_NAME.spice" "$OUT/mapped/xschem/$CORE_NAME.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
```

Expect `status` to be `PASS` and `checked_terminals` to be 1,901 for the counter or 1,961 for PDM. This check covers cell pins and their connections.
