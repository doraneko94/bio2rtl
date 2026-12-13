# bio2rtl — Baochip Hackathon 2026

[日本語](README_ja.md) · [Get the submission](#get-files) · [Choose an environment](#environment) · [Analyze and generate RTL](#demo-bio2spec) · [Test on Dabao](#dabao) · [Compare hardware](#demo-fpga) · [Rebuild](#rebuild) · [Settings](#project-settings) · [Results](#results)

**bio2rtl helps you choose how to implement a function you prototyped on Baochip.** Use the same BIO program to compare off-the-shelf ICs and microcontrollers or generate dedicated logic for an FPGA or ASIC.

BIO is Baochip’s programmable I/O engine. It reads pins, processes data and drives outputs independently of the main CPU. Consider a BIO program that counts pulses continuously and updates a display only when a capture signal arrives.

| Design question | Command | What you get for the counter |
|---|---|---|
| Can I use standard ICs or another microcontroller? | `bio2rtl spec` (bio2spec) | A three-chip design with a counter, a register and a reset inverter, plus pin requirements and throughput estimates for MCU candidates |
| What logic would I need on an FPGA? | `bio2rtl deploy` | Synthesizable SystemVerilog (RTL) with no CPU or instruction memory |
| How large would a custom chip be? | `bio2rtl build` | A schematic and netlists for a core using 318 TR-1um standard cells |

**bio2spec** runs as `bio2rtl spec`. It lets you compare pin counts and processing rates before porting your program to each candidate MCU.

## Start with just the disassembly

**WSL Bash.** After [installing the CLI](docs/SETUP_en.md#install-cli), copy [counter.dis](examples/counter_capture_8bit/counter.dis) into an empty directory. This file contains the disassembly and the machine code. Run either or both commands there.

```bash
bio2rtl spec counter.dis
bio2rtl deploy counter.dis
```

- Open `build/counter/spec/report.html` in a browser to see the functional diagram, candidate parts, wiring and conditions for use.
- `build/counter/deploy/core.sv` contains the dedicated logic. The surrounding circuit controls when it samples the inputs.

Neither command needs a TOML file for these demos. New users can [run both examples from the repository](#demo-bio2spec) or [read the included reports](#reports) without installing the CLI.

![The counter increments on GPIO1 falling edges. A GPIO2 rising edge copies the count to the eight output pins.](examples/counter_capture_8bit/report/architecture.svg)

**Reading the diagram**  F1 counts pulses. F2 holds the value shown on the LEDs. The display stays unchanged until GPIO2 rises, even if more pulses arrive on GPIO1. A high level on GPIO3 clears both registers.

## Two demos

| Demo | What to look for | Included design files |
|---|---|---|
| [1. Counter with capture register](#demo-1-counter-with-capture-register) | Capture a count of six. Count three more pulses. The display stays at six until the next capture. | [Block diagram](examples/counter_capture_8bit/report/architecture.svg) · [IC wiring](examples/counter_capture_8bit/wiring.md) · [RTL](examples/counter_capture_8bit/fpga/core.sv) |
| [2. Serial-input pulse-density modulator](#demo-2-serial-input-pulse-density-modulator) | Send a byte to change the fraction of ticks for which an LED is on. This is pulse-density modulation (PDM). | [Block diagram](examples/serial_pdm_8bit/report/architecture.svg) · [IC wiring](examples/serial_pdm_8bit/wiring.md) · [RTL](examples/serial_pdm_8bit/fpga/core.sv) |

Start with the counter for a visual check of each step. One Dabao board generates the test signals and runs the BIO program. The FPGA and discrete ICs are optional comparison targets.

> **Hardware status**  Both demos have simulation results and generated circuits. Tests on Dabao, ULX3S and discrete ICs are pending. The LED states and waveforms below are expected results. [Verification scope](#results)

<a id="environment"></a>

## Choose your environment

On Windows, choose the environment for the task you want to complete. The [setup guide](docs/SETUP_en.md) includes installation steps and checks.

| Task | Environment | Next step |
|---|---|---|
| View the diagrams and candidate parts | A Windows browser | [Open the included reports](#reports) |
| Run either demo on Dabao | [Windows PowerShell](docs/SETUP_en.md#windows) | [Install the demo app and upload the BIO program](#dabao) |
| Load the included `top.bit` on ULX3S | Windows PowerShell and [openFPGALoader](docs/SETUP_en.md#programmer) | [Compare the FPGA with Dabao](#demo-fpga) |
| Compare parts with `spec` or generate RTL with `deploy` | [Standard Ubuntu on WSL](docs/SETUP_en.md#ubuntu) and Rust | [Analyze both demos on a PC](#demo-bio2spec) |
| Run `bio2rtl build` and open the resulting `.sch` in Xschem | We recommend [ISHI-kai’s OpenSUSI-TR10 WSL image](docs/SETUP_en.md#ishi) | [Generate and open the counter schematic](docs/SETUP_en.md#pdk) |

**One WSL distribution is enough.** The ISHI-kai image also supports analysis and RTL generation. Add [the tools for each stage](docs/SETUP_en.md#tools) if you plan to simulate or synthesize the designs. `cargo build` compiles the tool itself. `bio2rtl build` generates a dedicated circuit from a BIO program.

<a id="get-files"></a>

## Get the files

The submission branch is `submission/hackathon-2026`. **To read the reports without installing tools**, extract the [submission ZIP](https://github.com/doraneko94/bio2rtl/archive/refs/heads/submission/hackathon-2026.zip) and [open the included reports](#reports).

For board work, run the following commands in **Windows PowerShell**. For analysis and circuit generation, use **WSL Bash**. If you plan to do both, keep one checkout in a Windows working folder and another under your WSL home directory (`cd ~`).

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

Run subsequent commands from the repository root in the indicated environment. On native Linux, use Bash for the WSL steps.

For an existing checkout, run `git branch --show-current` to confirm the branch. To update a checkout of the submission branch, save your local work and run `git pull --ff-only`. If you use both Windows and WSL, verify that `git rev-parse --short HEAD` prints the same revision in both copies.

## Choose how to try the demos

[Analyze a `.dis` file on your PC](#demo-bio2spec) without a board, or [upload `program.bin` to Dabao](#dabao) without analyzing the program or generating RTL first.

| Demo | Directory in the repository | Analyze on the PC | Upload to Dabao |
|---|---|---|---|
| Counter | [examples/counter_capture_8bit](examples/counter_capture_8bit/) | `counter.dis` | `program.bin` (160 bytes) |
| Serial PDM | [examples/serial_pdm_8bit](examples/serial_pdm_8bit/) | `serial_pdm.dis` | `program.bin` (172 bytes) |

Each named listing is byte-identical to `program.dis` in its own directory. The distinct names keep both demos from writing to `build/program/` by default. After [reassembly](#rebuild), use the newly generated `program.dis` and `program.bin`.

<a id="reports"></a>

### Open the included reports

In your local `examples` folder, choose `counter_capture_8bit` or `serial_pdm_8bit`. Open `report/report.html` in a browser. Keep the SVG and JSON files alongside the HTML so the links work. GitHub displays the HTML source.

Preview the [PDM functions and pins](docs/report-design/corrections/after/pdm-1366-functions.webp), [MCU comparison](docs/report-design/corrections/after/pdm-1280-mcu.webp) or [counter GPIO assignments](docs/report-design/corrections/after/counter-1366-pins.webp) directly on GitHub.

<a id="demo-bio2spec"></a>

## Compare parts on a PC

**WSL Bash (standard Ubuntu is sufficient).** [Get the submission](#get-files) and [set up Rust, Cargo and a C linker](docs/SETUP_en.md#rust). Run the commands from the repository root. The executable includes the parts catalog, so analysis works offline after the build.

**1. Build bio2rtl.** Keep this Bash session open for the next steps.

```bash
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
```

**2. Generate reports.** Run the line for either demo or both. Each has its own output directory.

```bash
"$BIO2RTL" spec examples/counter_capture_8bit/counter.dis
"$BIO2RTL" spec examples/serial_pdm_8bit/serial_pdm.dis
```

**3. Open the results in a Windows browser.** Run `(cd build && explorer.exe .)` in WSL Bash. Open `counter/spec/report.html` for the counter or `serial_pdm/spec/report.html` for PDM. Each folder also contains the diagram (`architecture.svg`) and analysis data (`report.json`).

> **Repeat runs** Both `spec` and `deploy` protect existing files. If the destination contains files, append `-o build/counter/spec-2` or another new or empty directory to the command.

### Read the report

Start with **Summary**. Check the functions and GPIO counts. The counter has three inputs and eight outputs. PDM has five inputs and one output. Next, check the conditions for each candidate.

1. In **Functional architecture**, select a function ID such as F1 to locate it in the diagram and table. Trace the count from F1 to F2 or follow the feedback path from the PDM adder to its input.
2. Open **Discrete IC solutions** and inspect the first whole-circuit candidate. The counter uses three packages and the PDM uses five. Expand **Physical wiring diagram** for the numbered terminals. Partial implementations have their own list.
3. In **Microcontroller solutions**, **Required sampling rate** starts blank for both demos. For the PDM example, enter `50` and select `kHz`. The RP2040 and RP2350A meet this rate in the throughput model. Expand a device and check **GPIO assignment**. The Pico GP number and physical package pin appear in separate columns.
4. Under **Verification and limitations → Unresolved behavior**, check which operations the analysis could not account for. Even when the list is empty, board timing and electrical limits still require testing.

<a id="portable-rtl"></a>

### Generate portable RTL from the same input

**WSL Bash.** Use `$BIO2RTL` from step 1 above. You can skip the `spec` commands in step 2. The following commands recover the GPIO interface and behavior from the machine code and emit synthesizable SystemVerilog.

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/counter.dis
"$BIO2RTL" deploy examples/serial_pdm_8bit/serial_pdm.dis
```

| Demo | Generated RTL | Which core to use with the included ULX3S design |
|---|---|---|
| Counter | `build/counter/deploy/core.sv` | This matches the [included core](examples/counter_capture_8bit/fpga/core.sv). [top.sv](examples/counter_capture_8bit/fpga/top.sv) synchronizes inputs and divides the 25 MHz clock by 1,250. |
| Serial PDM | `build/serial_pdm/deploy/core.sv` | The [ULX3S top.sv](examples/serial_pdm_8bit/fpga/top.sv) expects a core with an internal synchronizer and divider. Use the [included core](examples/serial_pdm_8bit/fpga/core.sv) or the [timing-checked core from stage 2](#rebuild). |

Both commands generate a `sample-equivalent` core with an external sample enable. After reset, on each rising edge of `clk` with `sample_enable` high, the core reads the synchronized `sampled_gpio` inputs and publishes the previous result on `pad_data` (output levels) and `pad_oe` (output enables). The surrounding circuit sets the sample interval.

The same directory contains the original BIO machine code (`program.bin`) and the GPIO assignments, setting sources and verification status (`report.json`). To program the FPGA, [use the included `top.bit`](#demo-fpga) or [run synthesis and place-and-route](#rebuild).

<a id="dabao"></a>

## Test the program on Dabao

**Windows PowerShell.** [Set up the Windows tools](docs/SETUP_en.md#windows) and open the repository root on Windows. Both demos use the included `program.bin`. You can skip WSL and the bio2rtl build.

You need a Dabao, a USB data cable, jumper wires and low-current LEDs with one 2.2 kΩ resistor each. Demo 1 uses three jumpers and eight LEDs. Demo 2 uses five jumpers and one LED. A high-impedance probe can replace the LEDs.

| File | What runs on the board | How to load it |
|---|---|---|
| `apps.uf2` | The main CPU accepts `test` commands and drives the stimulus pins. | Build the console for the selected demo and copy it to the `BAOCHIP` drive. |
| `program.bin` | BIO reads those signals and drives the LED outputs. | Send the included binary over USB serial with `bio-loader`. |

**When changing demos, power down and disconnect all signal wiring before replacing both files.** For example, pin 27 changes from an output in demo 1 to an input in demo 2. The [loader](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs) restores its saved BIO image on boot.

### 1. Build and flash the demo console on Windows

1. Save a copy of the original app UF2 for recovery. Record the loader and kernel versions, the original BIO binary, pad list and Quantum frequency. The source backup in the build instructions only covers the console source files.
2. Check the [Xous instructions](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md) to confirm that the installed loader and kernel are compatible. Run the **first PowerShell block** in the [counter guide](examples/counter_capture_8bit/dabao-console/README.md) or the [PDM guide](examples/serial_pdm_8bit/dabao-console/README.md). It checks out Xous in a fresh directory, copies the two files for that demo and builds `apps.uf2` with `cargo xtask dabao dabao-console`.
3. Hold PROG while connecting USB. When the `BAOCHIP` drive appears, run the **second PowerShell block** of that guide in the same session to copy the UF2. Wait for the transfer, safely eject the drive and reboot with PROG. Continue here once USB serial appears.

<a id="bio-loader"></a>

### 2. Set up bio-loader and find the COM port on Windows

For both demos, install [this patched version of bio-loader](https://github.com/doraneko94/bio-loader/tree/d8ab3c70cd82f07390c69fab6192cf5c5fc69a35). It fixes a startup error after pipx installation and keeps the console from dropping replies when multiple lines arrive in a single read.

Use [Git, Python and pipx](docs/SETUP_en.md#windows) on the Windows PC where Dabao appears as a COM port. In PowerShell, **run only one of the following blocks.**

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

**Windows PowerShell.** Close any other serial terminal. Compare the list with and without the board connected. Replace `COM7` with the actual port.

```powershell
[IO.Ports.SerialPort]::GetPortNames()
$Port = 'COM7'
```

The tables use **[physical pin numbers on Dabao](https://baochip.github.io/dabao/pinout/)**. View the front of the board with USB at the top. For each LED, connect the output through a 2.2 kΩ resistor to the anode and connect the cathode to GND (pin 33). The aggregate current limit across pins is unverified. Use high-impedance probes to reduce the load.

Choose one demo. **Upload with the signal wires disconnected, power down to wire the board, then reconnect USB to run the test.** The 50 kHz setting requests a 20 µs BIO sampling interval. Demo 2 uses a separate target frequency for TICK.

[Demo 1 upload and wiring](#demo-1-counter-with-capture-register) · [Demo 2 upload and wiring](#demo-2-serial-input-pulse-density-modulator)

<a id="demo-1-counter-with-capture-register"></a>

## Demo 1. Capture and display an 8-bit count

The [BIO program](examples/counter_capture_8bit/program.S) increments on each falling edge of COUNT and saves the current byte on a rising edge of CAPTURE. The LEDs display the saved byte. A high RESET clears both the count and the saved value.

**Upload in Windows PowerShell** after installing the [counter console](#dabao).

```powershell
bio-loader --port $Port --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

Wait for `bio clk 50000`, `Clock config accepted` and `Reload complete`, then unplug USB.

**Wire with power off.** Connect the two pins in each row on the same Dabao.

| Host output | Signal | BIO input |
|---|---|---|
| 35 (PB5) | COUNT | 29 (PB1) |
| 2 (PC12) | CAPTURE | 31 (PB2) |
| 27 (PB11) | RESET | 32 (PB3) |

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 (LSB) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Output pin | 4 | 5 | 7 | 9 | 10 | 11 | 12 | 14 |

**Windows PowerShell.** Reconnect USB and update `$Port` if it changed.

```powershell
bio-loader --port $Port --console
```

**Dabao console.** At `Console ready`, enter `test` in the same terminal. Check that the help includes `test counter`, then enter the commands in the table one at a time.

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

**Upload in Windows PowerShell** after installing the [PDM console](#dabao). Remove all jumpers and LEDs from demo 1 first.

```powershell
bio-loader --port $Port --code examples/serial_pdm_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PB11,PB12,PC0'
```

Wait for `bio clk 50000`, `Clock config accepted` and `Reload complete`, then unplug USB.

**Wire with power off.** Make these five connections on one Dabao. Connect the LED and its resistor to pin 14 (PC0, PDM_OUT).

| Host output | Signal | BIO input |
|---|---|---|
| 35 (PB5) | DATA | 29 (PB1) |
| 2 (PC12) | SHIFT_CLK | 31 (PB2) |
| 34 (PB4) | LATCH | 32 (PB3) |
| 5 (PC10) | RESET_n (active low) | 27 (PB11) |
| 4 (PC11) | TICK | 26 (PB12) |

**Windows PowerShell.** Reconnect USB and update `$Port` if it changed.

```powershell
bio-loader --port $Port --console
```

**Dabao console.** At `Console ready`, enter `test` in the same terminal. Check that the help includes `test serialpdm`, then enter the following commands in order. The console accepts `start` after you have sent a level and reset the modulator.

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

**Stop the test in the Dabao console.** After setting level 0, wait for at least one tick before stopping. `stop` holds the last output. If the LED remains on, use `test serialpdm reset` before `close`. Reset clears the remainder and output while retaining the level.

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
| The console only prints usage | Enter `test` and look for `counter` or `serialpdm`. If the wrong demo appears, [switch the console and BIO program](#dabao). Otherwise check the subcommand and its arguments. |
| No response after a command | The command may have taken effect. Repeating `count` could add extra pulses. Check the signals, reset and repeat from a known state. |
| `Host pads unavailable` | Check for SD, QSPI, I²C or other users of the same pins. Resolve the conflict before continuing. |
| `Host pad release failed` | Retry the same demo’s `close` command until release succeeds, then exit the terminal. |

For recovery, power down and disconnect the test wiring. Use the [counter](examples/counter_capture_8bit/dabao-console/README.md) or [PDM](examples/serial_pdm_8bit/dabao-console/README.md) guide to restore the saved app UF2. Reload the original BIO with its own pads and frequency.

</details>

<a id="demo-fpga"></a>

## Compare an FPGA or discrete ICs with Dabao

**Windows and Dabao.** Use the included FPGA image or IC wiring tables to skip the WSL build. Repeat the same commands in the Dabao console and compare the outputs. You can add either target independently.

Prepare the wiring with power off. Branch each host output to the matching BIO and external inputs. Share ground, power boards separately, keep supply rails separate and give each output its own indicator. Drive signals only into powered devices.

### ULX3S 85K

Use an ECP5-85K board, revision v3.0.8 or v3.1.8. The square pad marks J1 pin 1. Connect Dabao pin 33 to J1-4 (GND) for both demos.

| Demo | Dabao host output → ULX3S input | Observe |
|---|---|---|
| Counter | COUNT 35 → J1-6, CAPTURE 2 → J1-8, RESET 27 → J1-7 | LEDs 0–7 correspond to D0–D7 |
| PDM | DATA 35 → J1-6, SHIFT_CLK 2 → J1-8, LATCH 34 → J1-7, RESET_n 5 → J1-10, TICK 4 → J1-9 | LED0 shows PDM_OUT |

**Windows PowerShell.** [Set up openFPGALoader for Windows](docs/SETUP_en.md#programmer). Leave the signal jumpers open and connect the FTDI USB port. Run `openFPGALoader -b ulx3s --detect` to confirm the target. From your Windows checkout, run only the command for your demo.

For the counter, run the following command.

```powershell
openFPGALoader -b ulx3s -m examples/counter_capture_8bit/fpga/top.bit
```

For PDM, use the following command instead.

```powershell
openFPGALoader -b ulx3s -m examples/serial_pdm_8bit/fpga/top.bit
```

`-m` writes volatile SRAM. Reload after each power cycle. With both boards powered and the host stimulus still disabled, close the prepared jumpers. Run `bio-loader --port $Port --console` in Windows PowerShell. Repeat the sequence from `init` in the Dabao console and compare the onboard LEDs with the Dabao outputs.

### Discrete ICs

The ICs need no programming. Wire them with the power off. After powering up, repeat the demo commands in the **Dabao console**.

| Demo | Parts used in the wiring table | Timing condition |
|---|---|---|
| [Counter pinout](examples/counter_capture_8bit/wiring.md) | One each of SN74HC393N, SN74HC273N and SN74HC04N | Allow the count to propagate to the upper bits before CAPTURE. |
| [PDM pinout](examples/serial_pdm_8bit/wiring.md) | One each of TC74HC595AP(F), SN74HC273N and TC74HC175AP(F), plus two CD74HC283E | Shift eight bits before LATCH. Let both adders settle before TICK. |

Use 3.3 V and a 100 nF bypass capacitor at each IC. Follow the [counter](examples/counter_capture_8bit/README.md) or [PDM](examples/serial_pdm_8bit/README.md) wiring guide for 10 kΩ input resistors and LEDs. The PDM table uses Toshiba equivalents for the suggested SN74HC595N and SN74HC175N. **Leave NC pins open. U5 (TC74HC175AP) pin 10 is an output. Never tie it to ground.**

BIO and the FPGA sample periodically. The discrete circuits react directly to pin edges. Separate counter events by at least 10 ms. BIO saves the incremented value if COUNT and CAPTURE occur in the same sample. The discrete circuit has no such guarantee for simultaneous edges.

<a id="rebuild"></a>

## Rebuild from source

Skip this section when testing the included files on hardware. For a rebuild, [add tools for the stages you need](docs/SETUP_en.md#tools) and start at the repository root in WSL.

- **Stage 1 alone** works on standard Ubuntu WSL for simulation and reassembly.
- **Stage 2 uses `bio2rtl build`.** If you plan to reach that stage, we recommend using the ISHI-kai distribution from stage 1. After stage 2, go to stage 3 for the FPGA or straight to stage 4 for Xschem.

**Keep the same WSL Bash session open** so variables such as `$OUT` carry over between stages. Stop at the first error.

<details>
<summary>1. Check the included binary in the official simulator on WSL</summary>

**WSL Bash.** Complete step 1 of [Compare parts on a PC](#demo-bio2spec) and [prepare the simulation tools](docs/SETUP_en.md#tools). Fetch and build [bio-sim](https://github.com/baochip/bio-sim) once.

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

**To test the reassembled program on Dabao**, first confirm that `cmp` found no differences. In WSL Bash, run `(cd "$INPUT" && explorer.exe .)`. Copy `program.bin` to the Windows repository root as `demo-program.bin`. In **Windows PowerShell**, change only the argument to `--code` to `.\demo-program.bin` in the upload command for [demo 1](#demo-1-counter-with-capture-register) or [demo 2](#demo-2-serial-input-pulse-density-modulator).

</details>

<details>
<summary>2. Check the IC wiring and generate a TR-1um circuit and timing-checked RTL on WSL</summary>

**WSL Bash (ISHI-kai recommended).** Keep the variables from stage 1. The wiring check should print `3 packages matched` or `5 packages matched`.

```bash
"$BIO2RTL" spec "$INPUT/$LISTING" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

Install [Yosys with SAT and ABC, Verilator, Make and a C++ compiler](docs/SETUP_en.md#tools). The `bio2rtl build` command maps the design to TR-1um. The proof tools produce evidence of instruction execution and GPIO behavior from the official BIO RTL. The `deploy` command checks input sampling and output timing against that evidence and the [demo’s timing settings](#project-settings).

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
"$BIO2RTL" build "$INPUT/$LISTING" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$INPUT/$LISTING" "$OUT/mapped" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$INPUT/$LISTING" -c "$D/project.toml" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

Inspect `$OUT/timed/core.sv` and the `levels` field in `$OUT/timed/report.json`. Compare with the [recorded results](#results). Structural Verilog, SPICE and Xschem files are under `$OUT/mapped`.

</details>

<details>
<summary>3. Build a ULX3S bitstream on WSL</summary>

**WSL Bash (same session as stage 2).** Continue from stage 2 with [nextpnr-ecp5 and Project Trellis ecppack](docs/SETUP_en.md#tools). The counter board wrapper handles input synchronization and clock division. **For the counter only**, generate the matching core.

```bash
"$BIO2RTL" deploy "$INPUT/$LISTING" -o "$OUT/sample"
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

Read resource use and the post-route clock estimate in `route.json`. Record the tool versions and hashes.

**To test the new bitstream**, run `(cd "$OUT/fpga" && explorer.exe .)` in WSL Bash. Copy `top.bit` from that folder to your Windows repository root as `demo-top.bit`. After [connecting and detecting ULX3S](#demo-fpga), run this command in **Windows PowerShell** in place of the command for the included image.

```powershell
openFPGALoader -b ulx3s -m .\demo-top.bit
```

</details>

<a id="demo-asic"></a>

<details>
<summary>4. Open the TR-1um schematic in Xschem on ISHI-kai WSL and check its connections</summary>

**WSL Bash (same session as stage 2).** [Check Xschem and the TR-1um PDK](docs/SETUP_en.md#pdk). Skip the following download if you already have a working PDK. Otherwise fetch the pinned revision.

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

**Continue in WSL Bash.** Compare the SPICE netlist exported by Xschem with the one produced by bio2rtl, then open the schematic.

```bash
CORE_NAME="${LISTING%.dis}_core"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/$CORE_NAME.spice" "$OUT/mapped/xschem/$CORE_NAME.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
```

Expect `status` to be `PASS` and `checked_terminals` to be 1,901 for the counter or 1,961 for PDM. This check covers cell pins and their connections.

</details>

<a id="results"></a>

## Results and limits

| Item | Counter | Serial-input PDM |
|---|---:|---:|
| Machine code / inputs → outputs | 160 bytes / 3 → 8 | 172 bytes / 5 → 1 |
| Matching DATA/OE observations in the official simulator | 574 / 574 | 286 / 286 |
| Dabao input sampling interval requested at 50 kHz | 20 µs | 20 µs |
| ULX3S sampling interval (divider at 25 MHz) | 50 µs (1,250) | 20.48 µs (512) |
| ULX3S combinational elements / flip-flops | 61 / 44 | 56 / 51 |
| TR-1um core cells / sum of cell areas | 318 / 1,309,548.18 µm² | 333 / 1,318,280.88 µm² |
| Proofs for the timed circuits | [L1–L3 PASS, L4 UNKNOWN](examples/counter_capture_8bit/asic/time-proof.json) | [L1–L3 PASS, L4 UNKNOWN](examples/serial_pdm_8bit/asic/time-proof.json) |
| Dabao, ULX3S and discrete IC bench tests | NOT_TESTED | NOT_TESTED |

**The checks use different sampling intervals.** The [official simulator test](docs/practical/preflight.md) reads live GPIO at the 50 kHz setting requested on Dabao. The timing proofs use a 25 MHz clock and the dividers shown above. They assume synchronized inputs, GPIO sampling and output updates at Quantum boundaries, and the specified restart sequence.

- **Proved** for the timed circuits — mapping machine code to logic (L1), internal state updates (L2) and external behavior after initialization (L3). The [core generated without a configuration](#portable-rtl) carries no such timing proof.
- **Open** — equivalence from power-on through loading and initialization (L4). Short-pulse capture, delays and jitter require bench measurements.

The PDM tests also compared the output with [models of the discrete IC circuit](docs/practical/listing-cli.md) over 256 ticks at each of 256 settings, or 65,536 ticks. The TR-1um area totals cover core cells and exclude I/O pads and power-on reset circuitry.

<details>
<summary>Automated tests and what the 38/44 result covers</summary>

All four [CI jobs for the submission at d1f23ed](https://github.com/doraneko94/bio2rtl/actions/runs/49100158754) passed. The installed CLI generated reports and RTL from each demo’s `.dis` file alone. For five existing circuits, the TR-1um cell counts and areas matched the baseline with and without support logic (ten comparisons).

The [fixed set of 44 inputs](docs/semiconductor-selection/verification.json) is separate from the two demos above. All 44 produced reports. For **38 of 44**, the proof established that the decoded program and the reconstructed circuit update their state and pin outputs identically for the same sequence of input samples after initialization.

- 37 passed a single whole-circuit proof. One large filter timed out in that check and passed a [partitioned proof](docs/research-questions/functional-mapping/reconstruction/README.md).
- The divide-by-four circuit and I²C target passed separate state-transition proofs for qualified events.
- Four original binaries contain unintended Quantum waits that prevent a proof of periodic updates. The [corrected binaries](docs/semiconductor-selection/repaired/README.md) each passed a finite comparison over 512 samples. Those checks are outside the 38 proofs.

</details>

[Demo UF2 hashes and preflight tests](docs/practical/preflight.md) · [Demo RTL and reproduction steps](docs/practical/listing-cli.md) · [Report checks](docs/report-design/corrections/README.md) · [Results for 31 BIO images](docs/qualification/README.md)

<a id="project-settings"></a>

## Use your own BIO program

**WSL Bash.** [Install the CLI](docs/SETUP_en.md#install-cli) and disassemble the linked program, keeping the machine bytes alongside the instructions. For example, run `bio2rtl spec sensor.dis` and open `build/sensor/spec/report.html`. Check **Verification and limitations → Unresolved behavior** for operations the analysis could not resolve.

### When to supply a project file

- **Inspect a program or generate portable RTL.** You can run `spec` with just a `.dis` file. If BIO samples GPIO on a periodic interval (a Quantum) and the compiler can extract one update per interval, `bio2rtl deploy sensor.dis` can also generate portable RTL. It recovers GPIO numbers and directions from the machine code. Signals have names such as `GPIO1` by default. Rename individual signals in the optional `[pins]` table in the [project file](docs/TOML.md).
- **Specify timing.** The host sets the reference clock and divider. Use `check` to validate the configuration and `build` to map the circuit to TR-1um. A timing-equivalent `deploy` also requires [independent evidence supplied with `--timing-evidence`](#rebuild).
- **Use an external signal as a clock or select special I/O cells.** Describe the wiring and operating conditions in the [detailed TOML format](docs/TOML.md).

The [counter’s project.toml](examples/counter_capture_8bit/project.toml) has three settings.

```toml
mode = "timing-equivalent"
clock_hz = 25000000
divider = 1250
```

This `mode` requests verification of input and output timing. Divide the reference frequency (`clock_hz`) by `divider` to get the sampling rate. The counter uses 25 MHz ÷ 1,250 for 20 kHz (every 50 µs). [Serial PDM](examples/serial_pdm_8bit/project.toml) uses 25 MHz ÷ 512 for about 48.83 kHz (every 20.48 µs).

Select `project.toml` with `-c project.toml`. Without `-c`, the CLI looks for `bio2rtl.toml` beside the listing and then in the working directory. The bundled `project.toml` files apply only when selected explicitly.

[CLI reference](docs/CLI.md) · [Part selection](docs/BIO2SPEC_ALLOCATION.md) · [MCU examples](docs/BIO2SPEC_PRODUCTION.md) · [Timing checks](docs/io-timing/README.md) · [Previous submission’s divider and I²C bench guide](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README.md#demo-fpga) · [Apache-2.0](LICENSE)
