# Regenerate reports and circuits from BIO machine code

[Hardware walkthrough](../README.md) · [日本語](REBUILD_ja.md) · [Files](#files) · [Portable RTL](#portable-rtl) · [Timing settings](#project-settings) · [Reproduction tests](#rebuild)

This guide reproduces the checks for the bundled assembly programs. Their machine code differs from the machine code built from `main.c` in the README. Keep the inputs, validation data and output directories for each build separate.

<a id="files"></a>

## Inputs and outputs

Run the commands in WSL, from the root of the `bio2rtl` repository. Files under `examples/` ship with the demos. Commands write new files under `build/`. The table shows default paths when you omit `-o`.

| Purpose | Counter | Serial PDM |
|---|---|---|
| Input to `spec` and `deploy` | [examples/counter_capture_8bit/counter.dis](../examples/counter_capture_8bit/counter.dis) | [examples/serial_pdm_8bit/serial_pdm.dis](../examples/serial_pdm_8bit/serial_pdm.dis) |
| `spec` analysis report | `build/counter/spec/report.html` | `build/serial_pdm/spec/report.html` |
| `deploy` circuit description | `build/counter/deploy/core.sv` | `build/serial_pdm/deploy/core.sv` |
| BIO machine code extracted by `deploy` | `build/counter/deploy/program.bin` | `build/serial_pdm/deploy/program.bin` |
| `deploy` GPIO assignments, settings and verification results | `build/counter/deploy/report.json` | `build/serial_pdm/deploy/report.json` |
| Included binary to send to Dabao | `examples/counter_capture_8bit/program.bin` (160 bytes) | `examples/serial_pdm_8bit/program.bin` (172 bytes) |
| ULX3S bitstream built from assembly | `examples/counter_capture_8bit/fpga/top.bit` | `examples/serial_pdm_8bit/fpga/top.bit` |

The files `counter.dis` and `serial_pdm.dis` are each byte-for-byte copies of `program.dis` in their respective demo directories. The different names keep default output paths separate. If you change the assembly, use the fresh `program.dis` and `program.bin` from [reassembly](#sim).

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
4. Under **Verification and limitations → Unresolved behavior**, check which operations the analysis could not account for.

`bio2rtl spec` checks the machine code and circuit configuration against the [hardware test records](VERIFICATION.md). If they match the C build used in the README, the regenerated report shows the behavior verified on Dabao’s BIO, the ULX3S and the discrete IC circuit. For the assembly listings used here, the report distinguishes the C build’s hardware results from the assembly build’s digital comparisons.

Preview the [PDM functions and pins](report-design/corrections/after/pdm-1366-functions.webp), [MCU comparison](report-design/corrections/after/pdm-1280-mcu.webp) or [counter GPIO assignments](report-design/corrections/after/counter-1366-pins.webp) directly on GitHub.

<a id="portable-rtl"></a>

## Generate portable RTL

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/counter.dis
"$BIO2RTL" deploy examples/serial_pdm_8bit/serial_pdm.dis
```

Both commands generate a `sample-equivalent` core. The surrounding circuit sets the sampling interval. After reset, when `sample_enable` is high, the core reads the synchronized `sampled_gpio` inputs on the rising edge of `clk` and publishes the previous result on `pad_data` (output levels) and `pad_oe` (output enables).

Select the demo’s `project.toml` to emit a complete FPGA circuit with two input synchronizer stages and divide-by-500 sampling. [FPGA](#bitstream) · [BIO → FPGA → IC](practical/replacement-demo.md)

<a id="project-settings"></a>

## Use your own BIO program

**WSL Bash.** [Install the CLI](SETUP_en.md#install-cli) and prepare a `.dis` listing that includes the linked program’s machine code and instructions. For `sensor.dis`, run `bio2rtl spec sensor.dis` and open `build/sensor/spec/report.html`. Check **Verification and limitations → Unresolved behavior** for operations the analysis could not resolve.

### When to supply a project file

- **Inspect a program or generate portable RTL.** You can run `spec` with just a `.dis` file. If BIO samples GPIO on a periodic interval (a Quantum) and the compiler can extract one update per interval, `bio2rtl deploy sensor.dis` can also generate portable RTL. It recovers GPIO numbers and directions from the machine code. Signals have names such as `GPIO1` by default. Rename individual signals in the optional `[pins]` table in the [project file](TOML.md).
- **Specify timing.** The host sets the reference clock and divider. Use `check` to validate the configuration and `build` to map the circuit to TR-1um. A timing-equivalent `deploy` also requires [independent evidence supplied with `--timing-evidence`](#timed).
- **Use an external signal as a clock or select special I/O cells.** Describe the wiring and operating conditions in the [detailed TOML format](TOML.md).

The [counter’s timing configuration](../examples/counter_capture_8bit/timing.toml) has three settings.

```toml
mode = "timing-equivalent"
clock_hz = 25000000
divider = 1250
```

Select `timing-equivalent` to verify when the circuit reads inputs and updates outputs. Divide the reference frequency (`clock_hz`) by `divider` to get the sampling rate. The counter uses 25 MHz ÷ 1,250 for 20 kHz (every 50 µs). [Serial PDM](../examples/serial_pdm_8bit/timing.toml) uses 25 MHz ÷ 512 for about 48.83 kHz (every 20.48 µs).

For the timing proof, select `-c timing.toml`. For the clocked FPGA or ASIC demo, select `-c project.toml`. If you omit the option, the CLI searches for `bio2rtl.toml` beside the `.dis` file first, then in the working directory. The bundled `project.toml` files apply only when selected explicitly.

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
"$BIO2RTL" check "$INPUT/$LISTING" -c "$D/timing.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

Look for `CONFIG PASS` followed by `574 settled DATA/OE observations matched` for the counter or `286 settled DATA/OE observations matched` for PDM. These checks compare both output levels (DATA) and output enables (OE). See `$OUT/apb/official.log`. **If you are using the included files, continue to stage 2.**

**To reassemble the program in WSL**, add GNU binutils with RV32I support (Ubuntu package `binutils-riscv64-linux-gnu`) and run the following commands.

```bash
INPUT="$OUT/assembly"
python3 examples/assemble_bio.py "$D/program.S" "$BIO_SIM" "$INPUT"
cp "$INPUT/program.dis" "$INPUT/$LISTING"
cmp "$D/program.bin" "$INPUT/program.bin"
```

For an unchanged program, `linked_errors` should be empty and `cmp` should exit silently. Run the following checks on the new `program.dis` and `program.bin`. Subsequent stages will use the new files as well. If you change the program, review the expected outputs and pin assignments.

```bash
"$BIO2RTL" check "$INPUT/$LISTING" -c "$D/timing.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb-reassembled" --divider 500 --quantum-hz 50000
```

**To test the reassembled program on Dabao**, first confirm that `cmp` found no differences. In WSL, run `cp "$INPUT/program.bin" /mnt/c/bio-demo/demo-program.bin`. In Windows PowerShell, switch to `C:\bio-demo`. In the upload command for [the counter](../README.md#bio-upload) or [PDM](../examples/serial_pdm_8bit/README_en.md#pdm-test), change only the `--code` argument to `.\demo-program.bin`.

<a id="timed"></a>

### 2. Check the IC wiring and generate a TR-1um circuit and timing-checked RTL on WSL

**WSL Bash (ISHI-kai recommended).** Keep the variables from stage 1. The wiring check should print `3 packages matched` or `5 packages matched`.

```bash
"$BIO2RTL" spec "$INPUT/$LISTING" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

Install [Yosys with SAT and ABC, Verilator, Make and a C++ compiler](SETUP_en.md#tools). The `bio2rtl build` command maps the design to TR-1um. The proof tools produce evidence of instruction execution and GPIO behavior from the official BIO RTL. The `deploy` command checks input sampling and output timing against that evidence and the [demo’s timing settings](#project-settings).

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
"$BIO2RTL" build "$INPUT/$LISTING" -c "$D/timing.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$INPUT/$LISTING" "$OUT/mapped" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$INPUT/$LISTING" -c "$D/timing.toml" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

Inspect `$OUT/timed/core.sv` and `$OUT/timed/report.json`. For both assembly demos, the `levels` field should report PASS for L1–L3 and UNKNOWN for L4. Structural Verilog, SPICE and Xschem files are under `$OUT/mapped`.

<a id="bitstream"></a>

### 3. Generate the ULX3S bitstream

Use the variables from stage 1. The same synthesis steps work for the C and assembly builds.

```bash
"$BIO2RTL" deploy "$INPUT/$LISTING" -c "$D/project.toml" -o "$OUT/fpga"
TOP="${LISTING%.dis}"
(cd "$OUT/fpga" && yosys -p "read_verilog -sv core.sv; synth_ecp5 -top $TOP -json synth.json")
cp "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json --write routed.json)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
sha256sum "$OUT/fpga/top.bit"
```

Read resource use and the post-route clock estimate in `route.json`. The `routed.json` file contains the placed and routed design for the [counter’s 12-pin check](../examples/counter_capture_8bit/README_en.md#check-pins). Record the tool versions and hashes.

**To test the new bitstream**, run `cp "$OUT/fpga/top.bit" /mnt/c/bio-demo/demo-top.bit` in WSL. Connect the FTDI USB port on the ULX3S. Start the OSS CAD Suite Command Prompt from Windows PowerShell.

```powershell
C:\Tools\oss-cad-suite\start.bat
```

Program the board in the Command Prompt that opens.

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\demo-top.bit
```

For PDM, finish the BIO test by setting the level to 0 and waiting at least one TICK. For both demos, run `test close` and wait for `Released`. Then run `bio clear` and wait for `CLEAR`.

Turn off power and remove the jumpers to the BIO inputs. Move the same external LEDs and their individual 2.2 kΩ resistors to the FPGA, then to the discrete IC circuit. Connect the grounds and keep the positive supplies separate. Power both boards before connecting the main CPU’s signal wires directly to the circuit under test. Keep the BIO stopped and use the same UF2 firmware throughout. [Wiring and console sequence](practical/replacement-demo.md)

<a id="schematic"></a>

### 4. Open the TR-1um schematic in Xschem on ISHI-kai WSL and check its connections

**Use the WSL Bash session from stage 2.** [Check Xschem and the TR-1um PDK](SETUP_en.md#pdk). The generated circuit name comes from the name of the original `.dis` file.

**Continue in WSL Bash.** Compare the SPICE netlist exported by Xschem with the one produced by bio2rtl, then open the schematic.

```bash
CORE_NAME="${LISTING%.dis}_core"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/$CORE_NAME.spice" "$OUT/mapped/xschem/$CORE_NAME.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
```

Check that `status` is `PASS`. In the archived timing builds, `checked_terminals` was 1,901 for the counter and 1,961 for PDM. The count depends on the mapped cells and synthesis tool version.
