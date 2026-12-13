# bio2rtl

[日本語](README_ja.md) · [Compare parts on a PC](#demo-bio2spec) · [Test the program on Dabao](#dabao) · [Compare hardware](#demo-fpga) · [Rebuild from source](#rebuild)

**Prototype an I/O function on Baochip, then use the same program to choose how to build it into a product.** bio2rtl generates dedicated logic and identifies off-the-shelf parts that could implement the function.

BIO is Baochip’s programmable I/O engine. It samples pins, processes data and drives outputs independently of the main CPU. Suppose your BIO program counts pulses but only updates a display when it receives a capture signal. The disassembly of the executable, including the machine code (`.dis`), gives you a starting point for three design decisions.

| Question | Command | Result for the counter |
|---|---|---|
| Can I use standard ICs or another microcontroller? | `bio2rtl spec` (bio2spec) | A three-chip design with a counter, a register and a reset inverter, plus pin requirements and timing estimates for MCU candidates |
| What logic would I need on an FPGA? | `bio2rtl deploy` | Synthesizable SystemVerilog with no CPU or instruction memory |
| How large would a custom chip be? | `bio2rtl build` | A schematic and netlists for a core using 318 TR-1um standard cells |

**bio2spec is part of bio2rtl.** You can compare parts before porting the software to another MCU or installing FPGA tools.

## Two demos

| Demo | What to look for | Included design files |
|---|---|---|
| [1. Counter with capture register](#demo-1-counter-with-capture-register) | Capture a count of six. Count three more pulses. The display stays at six until the next capture. | [Block diagram](examples/counter_capture_8bit/report/architecture.svg) · [IC wiring](examples/counter_capture_8bit/wiring.md) · [RTL](examples/counter_capture_8bit/fpga/core.sv) |
| [2. Serial-input pulse-density modulator](#demo-2-serial-input-pulse-density-modulator) | Send a byte to change the fraction of ticks for which an LED is on. This is pulse-density modulation (PDM). | [Block diagram](examples/serial_pdm_8bit/report/architecture.svg) · [IC wiring](examples/serial_pdm_8bit/wiring.md) · [RTL](examples/serial_pdm_8bit/fpga/core.sv) |

Start with the counter for a visual check of each step. One Dabao board generates the test signals and runs the BIO program. The FPGA and discrete ICs are optional comparison targets.

> **Hardware status**  Both demos have simulation results and generated circuits. Tests on Dabao, ULX3S and discrete ICs are pending. The LED states and waveforms below are expected results. [Verification scope](#results)

## Get the files

Use Bash on Linux or WSL for the analysis, or Windows PowerShell for the Dabao test. Run the following commands in the environment you plan to use. If you already have a checkout, run `git branch --show-current` in its root and check that the branch matches the one below.

```sh
git clone --single-branch --branch feat/bio2spec-resource-allocation https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

## Choose how to try the demos

Each demo includes the same BIO program in two formats. **You can try either option on its own or do both in any order.**

| Comparison | [Compare parts on a PC](#demo-bio2spec) | [Test the program on Dabao](#dabao) |
|---|---|---|
| Goal | Find ICs or microcontrollers that could implement the same function. | Run the original BIO program and check its outputs. |
| Input | `program.dis` (disassembly) | `program.bin` (executable machine code) |
| Steps | Build bio2rtl and run `bio2rtl spec` to generate a report. | Build and flash the demo console, upload the BIO program with `bio-loader`, then power down before wiring. |
| What you can skip | Board setup and wiring | The bio2rtl build, part analysis and FPGA logic generation |
| Counter example | Look up the three suggested ICs and their connections in the report. | Count three more pulses after capturing six. Check that the LEDs stay at six until the next `capture` shows nine. |

**To read a report without building anything or connecting a board**, open the local copy of `report.html` for the [counter](examples/counter_capture_8bit/report/report.html) or [PDM](examples/serial_pdm_8bit/report/report.html) in your browser. GitHub displays the HTML source.

<a id="demo-bio2spec"></a>

## Compare parts on a PC

Run the commands below from the repository root to analyze both included programs. Use Linux or Ubuntu under WSL with [stable Rust and Cargo](https://rustup.rs/) and a host linker (Ubuntu’s `build-essential`). The executable includes the parts catalog and runs offline after the first build.

```bash
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
"$BIO2RTL" spec examples/counter_capture_8bit/program.dis -o build/counter
"$BIO2RTL" spec examples/serial_pdm_8bit/program.dis -o build/pdm
```

Open `build/counter/report.html` and `build/pdm/report.html`. In WSL, use `explorer.exe build` to find them. Each directory also contains the block diagram (`architecture.svg`) and the machine-readable results (`report.json`).

1. In **Functional architecture**, trace the counter output to its capture register or follow the feedback path from the PDM adder back to its input.
2. In **Specialist IC candidates**, find `CONDITIONAL_WHOLE` in the **Coverage** column. That row covers the whole function under the stated conditions. Expect **3** packages for the counter and **5** for PDM. Rows marked `PARTIAL` implement only part of the function.
3. Open **Discrete IC mapping** for pin assignments and **MCU specification comparison** for alternative microcontrollers. Check **Timing and verification** for assumptions and outstanding tests. The counter report lists the RP2040 as a conditional candidate. The PDM report does the same for the AVR32DA28.

### Generate FPGA logic from the same input (optional)

Use the counter disassembly to generate register-transfer level (RTL) code. It describes what the circuit stores and when it updates its outputs. In the same Bash session, choose a new or empty output directory.

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/program.dis \
  -c examples/counter_capture_8bit/fpga/project.toml -o build/counter-rtl
```

Compare `build/counter-rtl/core.sv` with the [included RTL](examples/counter_capture_8bit/fpga/core.sv). On ULX3S, the [board wrapper](examples/counter_capture_8bit/fpga/top.sv) synchronizes the inputs and divides the clock. The [pin constraints](examples/counter_capture_8bit/fpga/pins.lpf) map the signals to physical pins.

<a id="dabao"></a>

## Test the program on Dabao

Use the included `program.bin` for your demo. You can skip the part analysis and FPGA logic generation. Run the following commands from the bio2rtl repository root in Windows PowerShell.

You need a Dabao, a USB data cable, jumper wires and low-current LEDs with one 2.2 kΩ resistor each. Demo 1 uses three jumpers and eight LEDs. Demo 2 uses five jumpers and one LED. A high-impedance probe can replace the LEDs.

| File | What runs on the board | How to load it |
|---|---|---|
| `apps.uf2` | The main CPU accepts `test` commands and drives the stimulus pins. | Build the console for the selected demo and copy it to the `BAOCHIP` drive. |
| `program.bin` | BIO reads those signals and drives the LED outputs. | Send the included binary over USB serial with `bio-loader`. |

**When changing demos, power down and disconnect all signal wiring before replacing both files.** For example, pin 27 changes from an output in demo 1 to an input in demo 2. The [loader](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs) restores its saved BIO image on boot.

### 1. Install the console for your demo

1. Save a copy of the original app UF2 for recovery. Record the loader and kernel versions, the original BIO binary, pad list and Quantum frequency. The source backup in the build instructions only covers the console source files.
2. Prepare the [Xous build tools](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md) on Windows. Run the **first PowerShell block** in the [counter guide](examples/counter_capture_8bit/dabao-console/README.md) or the [PDM guide](examples/serial_pdm_8bit/dabao-console/README.md). It checks out Xous in a fresh directory, copies the two files for that demo and builds `apps.uf2` with `cargo xtask dabao dabao-console`.
3. Hold PROG while connecting USB. When the `BAOCHIP` drive appears, run the **second PowerShell block** of that guide in the same session to copy the UF2. Wait for the transfer, safely eject the drive and reboot with PROG. Continue here once USB serial appears.

### 2. Load the BIO program

For both demos, install [this patched version of bio-loader](https://github.com/doraneko94/bio-loader/tree/d8ab3c70cd82f07390c69fab6192cf5c5fc69a35). It fixes a startup error after pipx installation and keeps the console from dropping replies when multiple lines arrive in a single read.

Use Windows PowerShell on the PC where Dabao appears as a COM port. You need Git, Python 3.9 or later, and pipx. **Run only one of the following blocks.**

**First installation**

```powershell
pipx install "git+https://github.com/doraneko94/bio-loader.git@d8ab3c70cd82f07390c69fab6192cf5c5fc69a35"
bio-loader --help
```

**Replace an existing pipx installation of bio-loader**

```powershell
pipx install --force "git+https://github.com/doraneko94/bio-loader.git@d8ab3c70cd82f07390c69fab6192cf5c5fc69a35"
bio-loader --help
```

Check that `bio-loader --help` lists both `--port` and `--console` before continuing.

Close any other serial terminal. Compare the list with and without the board connected. Replace `COM7` with the actual port.

```powershell
[IO.Ports.SerialPort]::GetPortNames()
$Port = 'COM7'
```

With signal wiring disconnected, run the upload command for your demo below. Look for `bio clk 50000`, `Clock config accepted` and `Reload complete`. Unplug USB before wiring. The 50 kHz setting requests a 20 µs BIO sampling interval. The PDM test signal has a separate clock.

**All pin numbers refer to the [Dabao physical pinout](https://baochip.github.io/dabao/pinout/)** viewed from the front with USB at the top. Connect each output through its own 2.2 kΩ resistor to an LED anode, with the cathode at GND (pin 33). The aggregate output current limit is unverified. Use high-impedance probes to minimize loading.

Continue with the upload and wiring instructions for [demo 1](#demo-1-counter-with-capture-register) or [demo 2](#demo-2-serial-input-pulse-density-modulator).

<a id="demo-1-counter-with-capture-register"></a>

## Demo 1. Capture and display an 8-bit count

The [BIO program](examples/counter_capture_8bit/program.S) increments on each falling edge of COUNT and saves the current byte on a rising edge of CAPTURE. The LEDs display the saved byte. A high RESET clears both the count and the saved value.

**Upload in PowerShell** after installing the [counter console](#dabao).

```powershell
bio-loader --port $Port --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

**Wire with power off.** Connect the two pins in each row on the same Dabao.

| Host output | Signal | BIO input |
|---|---|---|
| 35 (PB5) | COUNT | 29 (PB1) |
| 2 (PC12) | CAPTURE | 31 (PB2) |
| 27 (PB11) | RESET | 32 (PB3) |

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 (LSB) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Output pin | 4 | 5 | 7 | 9 | 10 | 11 | 12 | 14 |

**Run the test.** Reconnect USB and update `$Port` if it changed. Run `bio-loader --port $Port --console` in PowerShell. After `Console ready`, enter these commands **one at a time in the console**.

| Command | Internal count | Display (hex) | LEDs on |
|---|---:|---|---|
| `test counter init` | — | Set up pins | Ignore |
| `test counter reset` | 0 | `00` | None |
| `test counter count 6` | 6 | `00` | None |
| `test counter capture` | 6 | `06` | D1, D2 |
| `test counter count 3` | 9 | `06` | D1, D2 |
| `test counter capture` | 9 | `09` | D0, D3 |
| `test counter reset` | 0 | `00` | None |
| `test counter close` | — | Release host pins | End of test |

**Check the hold function.** The display must stay at `06` for the next three counts and change to `09` only on the second `capture`. The message `Counter signal sequence complete` confirms that the host sent the stimulus. Read the LEDs or probes to verify the result. After `Released`, press Ctrl+C at the prompt.

[Pin details](examples/counter_capture_8bit/README.md) · [Repeat on FPGA or ICs](#demo-fpga) · [Rebuild the circuit](#rebuild)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

## Demo 2. Control LED brightness with serial PDM

The [BIO program](examples/serial_pdm_8bit/program.S) shifts in a byte most significant bit first. A rising LATCH edge commits the new level. Each rising TICK adds that level to the previous eight-bit remainder. A sum of 256 or more sets the output high. The low eight bits become the next remainder.

**Upload in PowerShell** after installing the [PDM console](#dabao). Remove all jumpers and LEDs from demo 1 first.

```powershell
bio-loader --port $Port --code examples/serial_pdm_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PB11,PB12,PC0'
```

**Wire with power off.** Make these five connections on one Dabao. Connect the LED and its resistor to pin 14 (PC0, PDM_OUT).

| Host output | Signal | BIO input |
|---|---|---|
| 35 (PB5) | DATA | 29 (PB1) |
| 2 (PC12) | SHIFT_CLK | 31 (PB2) |
| 34 (PB4) | LATCH | 32 (PB3) |
| 5 (PC10) | RESET_n (active low) | 27 (PB11) |
| 4 (PC11) | TICK | 26 (PB12) |

**Run the test.** Reconnect USB and update `$Port` if needed. Run `bio-loader --port $Port --console` in PowerShell. After `Console ready`, enter these four lines in order. The console requires both a level and a reset before it accepts `start`.

```text
test serialpdm init
test serialpdm level 0
test serialpdm reset
test serialpdm start
```

After `TICK enabled (1 kHz target)`, enter one command at a time. Leave a few seconds between commands to observe the change in brightness.

| Command | High outputs per 256 ticks | On-time with uniform ticks |
|---|---:|---:|
| `test serialpdm level 64` | 64 | 25% |
| `test serialpdm level 128` | 128 | 50% |
| `test serialpdm level 192` | 192 | 75% |
| `test serialpdm level 255` | 255 | 99.61% |
| `test serialpdm level 0` | 0 | 0% |

**Measure the density.** Probe TICK on pin 4 and PDM_OUT on pin 14 together. Once TICK resumes after a level change, sample the settled output after each of 256 consecutive rising edges. At `128` the output alternates high and low. The host targets 1 kHz, pauses TICK while shifting a new level and can stretch a period when the OS schedules other work.

**Shut down.** After setting level 0, wait for at least one tick before stopping. `stop` holds the last output. If the LED remains on, use `test serialpdm reset` before `close`. Reset clears the remainder and output while retaining the level.

```text
test serialpdm stop
test serialpdm close
```

After `Host pads released`, press Ctrl+C at the prompt. [Pin details](examples/serial_pdm_8bit/README.md) · [Rebuild the circuit](#rebuild)

<details>
<summary>Console troubleshooting and recovery</summary>

| Symptom | Action |
|---|---|
| No COM port | The `BAOCHIP` drive indicates programming mode. Reboot into run mode, check the port again and close competing terminals. |
| The console only prints `test` usage | Check the demo name, spaces in the command and the UF2 you installed. Each console supports one demo. |
| No response after a command | The command may have taken effect. Repeating `count` could add extra pulses. Check the signals, reset and repeat from a known state. |
| `Host pads unavailable` | Check for SD, QSPI, I²C or other users of the same pins. Resolve the conflict before continuing. |
| `Host pad release failed` | Retry the same demo’s `close` command until release succeeds, then exit the terminal. |

For recovery, power down and disconnect the test wiring. Use the [counter](examples/counter_capture_8bit/dabao-console/README.md) or [PDM](examples/serial_pdm_8bit/dabao-console/README.md) guide to restore the saved app UF2. Reload the original BIO with its own pads and frequency.

</details>

<a id="demo-fpga"></a>

## Compare an FPGA or discrete ICs with Dabao

Repeat the same console sequence and compare the outputs for the same input events. You can add either target independently.

Prepare the wiring with power off. Branch each host output to the matching BIO and external inputs. Share ground, power boards separately, keep supply rails separate and give each output its own indicator. Drive signals only into powered devices.

### ULX3S 85K

Use an ECP5-85K board, revision v3.0.8 or v3.1.8. The square pad marks J1 pin 1. Connect Dabao pin 33 to J1-4 (GND) for both demos.

| Demo | Dabao host output → ULX3S input | Observe |
|---|---|---|
| Counter | COUNT 35 → J1-6, CAPTURE 2 → J1-8, RESET 27 → J1-7 | LEDs 0–7 correspond to D0–D7 |
| PDM | DATA 35 → J1-6, SHIFT_CLK 2 → J1-8, LATCH 34 → J1-7, RESET_n 5 → J1-10, TICK 4 → J1-9 | LED0 shows PDM_OUT |

Leave the signal jumpers open and connect the FTDI USB port. Run `openFPGALoader -b ulx3s --detect` with [openFPGALoader](https://trabucayre.github.io/openFPGALoader/guide/install.html) on the OS with USB access. Confirm the target and load only the image for your demo.

For the counter, run the following command.

```sh
openFPGALoader -b ulx3s -m examples/counter_capture_8bit/fpga/top.bit
```

For PDM, use the following command instead.

```sh
openFPGALoader -b ulx3s -m examples/serial_pdm_8bit/fpga/top.bit
```

`-m` writes volatile SRAM. Reload after each power cycle. With both boards powered and the host stimulus still disabled, close the prepared jumpers. Reopen the Dabao console and repeat the sequence from `init` and compare the onboard LEDs with the Dabao outputs.

### Discrete ICs

| Demo | Parts used in the wiring table | Timing condition |
|---|---|---|
| [Counter pinout](examples/counter_capture_8bit/wiring.md) | One each of SN74HC393N, SN74HC273N and SN74HC04N | Allow the count to propagate to the upper bits before CAPTURE. |
| [PDM pinout](examples/serial_pdm_8bit/wiring.md) | One each of TC74HC595AP(F), SN74HC273N and TC74HC175AP(F), plus two CD74HC283E | Shift eight bits before LATCH. Let both adders settle before TICK. |

Use 3.3 V and a 100 nF bypass capacitor at each IC. Follow the [counter](examples/counter_capture_8bit/README.md) or [PDM](examples/serial_pdm_8bit/README.md) wiring guide for 10 kΩ input resistors and LEDs. The PDM table uses Toshiba equivalents for the suggested SN74HC595N and SN74HC175N. **Leave NC pins open. U5 (TC74HC175AP) pin 10 is an output. Never tie it to ground.**

BIO and the FPGA sample periodically. The discrete circuits react directly to pin edges. Separate counter events by at least 10 ms. BIO saves the incremented value if COUNT and CAPTURE occur in the same sample. The discrete circuit has no such guarantee for simultaneous edges.

<a id="rebuild"></a>

## Rebuild from source

The included files are sufficient for the bench tests. To change the BIO or regenerate the hardware, follow the stages below as far as needed. Keep the same Linux or WSL Bash session and stop at the first error.

<details>
<summary>1. Choose a demo and check the included binary in the official simulator</summary>

Start with the Rust build from [Compare parts on a PC](#demo-bio2spec). Add Python 3.10 or newer, Verilator, a C++ compiler and GNU Make. Fetch and build [bio-sim](https://github.com/baochip/bio-sim) once.

```bash
git clone https://github.com/baochip/bio-sim.git build/practical-bio-sim
git -C build/practical-bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C build/practical-bio-sim build
```

For the counter, set the following variables.

```bash
NAME=counter_capture_8bit
VECTORS=sequence.csv
Q=1250
```

For PDM, use these settings instead.

```bash
NAME=serial_pdm_8bit
VECTORS=vectors.json
Q=512
```

The following commands work for both demos. Each run gets a fresh `OUT` directory. `Q` sets the divider for circuit generation later. This simulation uses 25 MHz divided by 500 for both designs.

```bash
export BIO_SIM="$PWD/build/practical-bio-sim"
export BIO2RTL="$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")"
D="examples/$NAME"
mkdir -p build
OUT="$(mktemp -d "$PWD/build/$NAME.XXXXXX")"
echo "$OUT"
INPUT="$D"
"$BIO2RTL" check "$INPUT/program.dis" -c "$D/project.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

Look for `574 settled DATA/OE observations matched` for the counter or `286 settled DATA/OE observations matched` for PDM. These checks compare both output levels (DATA) and output enables (OE). See `$OUT/apb/official.log`.

**To reassemble the program**, add GNU binutils with RV32I support (Ubuntu package `binutils-riscv64-linux-gnu`) and run the following commands.

```bash
INPUT="$OUT/assembly"
python3 examples/assemble_bio.py "$D/program.S" "$BIO_SIM" "$INPUT"
cmp "$D/program.bin" "$INPUT/program.bin"
```

For an unchanged program, `linked_errors` should be empty and `cmp` should exit silently. Repeat the `check` and `simulate_demo.py` commands above to use the new `program.dis` and `program.bin`. If you change the program, review the expected outputs and pin assignments.

</details>

<details>
<summary>2. Check the IC wiring and generate a TR-1um circuit and timing-checked RTL</summary>

Keep the variables from stage 1. The wiring check should print `3 packages matched` or `5 packages matched`.

```bash
"$BIO2RTL" spec "$INPUT/program.dis" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

Use Yosys with SAT and ABC. The `build` command maps the design to TR-1um. The proof tools prepare evidence from the official BIO implementation. The `deploy` command uses this evidence to check when the circuit samples inputs and publishes outputs.

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
"$BIO2RTL" build "$INPUT/program.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$INPUT/program.dis" "$OUT/mapped" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$INPUT/program.dis" -c "$D/project.toml" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

Inspect `$OUT/timed/core.sv` and the `levels` field in `$OUT/timed/report.json`. Compare with the [recorded results](#results). Structural Verilog, SPICE and Xschem files are under `$OUT/mapped`.

</details>

<details>
<summary>3. Build a ULX3S bitstream</summary>

Continue from stage 2 with nextpnr-ecp5 and Project Trellis ecppack. The counter board wrapper handles input synchronization and clock division. **For the counter only**, generate the matching core.

```bash
"$BIO2RTL" deploy "$INPUT/program.dis" -c "$D/fpga/project.toml" -o "$OUT/sample"
CORE="$OUT/sample/core.sv"
```

**For PDM**, the core from stage 2 already includes synchronization and clock division.

```bash
CORE="$OUT/timed/core.sv"
```

Run the following commands for either demo.

```bash
mkdir -p "$OUT/fpga"
cp "$CORE" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' > synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json > route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
sha256sum "$OUT/fpga/top.bit" "$D/fpga/top.bit"
```

Read resource use and the post-route clock estimate in `route.json`. To test the new build, substitute `$OUT/fpga/top.bit` in the [programming instructions](#demo-fpga). Record the tool versions and hashes.

</details>

<a id="demo-asic"></a>

<details>
<summary>4. Open the TR-1um schematic in Xschem and check its connections</summary>

Complete stage 2 and prepare [Xschem and the TR-1um PDK](docs/SETUP.md). Point `PDK_ROOT` at your installation or fetch the recorded revision below.

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

Compare the SPICE netlist exported by Xschem with the one produced by bio2rtl, then open the schematic.

```bash
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/${NAME}_core.spice" "$OUT/mapped/xschem/${NAME}_core.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
```

Expect `status` to be `PASS` and `checked_terminals` to be 1,901 for the counter or 1,961 for PDM. This check covers cell pins and their connections.

</details>

<a id="results"></a>

## Results and limits

| Item | Counter | Serial-input PDM |
|---|---:|---:|
| Machine code / inputs → outputs | 160 bytes / 3 → 8 | 172 bytes / 5 → 1 |
| Official simulator DATA/OE observations | 574 | 286 |
| ULX3S sampling interval | 50 µs | 20.48 µs |
| ULX3S combinational elements / flip-flops | 61 / 44 | 56 / 51 |
| TR-1um core cells / sum of cell areas | 318 / 1,309,548.18 µm² | 333 / 1,318,280.88 µm² |
| Proofs for the timed circuits | [L1–L3 PASS, L4 UNKNOWN](examples/counter_capture_8bit/asic/time-proof.json) | [L1–L3 PASS, L4 UNKNOWN](examples/serial_pdm_8bit/asic/time-proof.json) |
| Dabao, ULX3S and discrete IC bench tests | NOT_TESTED | NOT_TESTED |

L1 covers mapping machine code to a circuit, L2 covers internal state updates and L3 covers external behavior after initialization. The proofs assume a 25 MHz clock, the specified divider, synchronized inputs, GPIO sampling and publication at Quantum boundaries, and the specified restart sequence. Equivalence from power-on through program loading (L4) remains open. Cell area excludes I/O pads and physical power-on reset circuitry.

Separate simulations exercised live GPIO reads as used by the Dabao loader. The PDM test also compared 256 ticks at each of 256 settings, or 65,536 output bits. Short-pulse capture, physical delays and jitter require bench measurements. [Test conditions](docs/practical/README.md) · [Revisions and hashes](docs/practical/verification.json) · [Results for 31 BIO images](docs/qualification/README.md)

## Use your own BIO program

Give `spec` a `.dis` file containing the machine code for your linked program. For circuit generation, specify the pins, clock and required behavior in the [project configuration](docs/TOML.md). Check **Unresolved behavior** in the report for gaps in the analysis.

[CLI reference](docs/CLI.md) · [Part selection](docs/BIO2SPEC_ALLOCATION.md) · [MCU examples](docs/BIO2SPEC_PRODUCTION.md) · [Timing checks](docs/io-timing/README.md) · [Archived divider and I²C bench guide](https://github.com/doraneko94/bio2rtl/blob/1af191ceb1ba5b86c3c860f7343980f22ae583bc/README.md#demo-fpga) · [Apache-2.0](LICENSE)
