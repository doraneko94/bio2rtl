# bio2rtl — Baochip Hackathon 2026

[日本語](README_ja.md) · [Setup](#environment) · [1. Dabao](#dabao) · [2. FPGA](#demo-fpga) · [3. Discrete ICs](#demo-ic) · [4. TR-1um](#demo-asic) · [Results](#results) · [Rebuild](#rebuild)

**bio2rtl turns a Baochip BIO program into logic for an FPGA or ASIC.** BIO is a programmable I/O engine that runs independently of the main CPU. The built-in **bio2spec** analysis (`bio2rtl spec`) also uses the machine code to identify discrete IC combinations and microcontrollers that could meet the pin and processing requirements.

Start with the counter. Run it on Dabao, then send the same signals to an FPGA and a discrete IC circuit to compare outputs. Finally, open the ASIC schematic in Xschem.

| Demo | What to observe | For Dabao alone |
|---|---|---|
| [8-bit counter with capture](examples/counter_capture_8bit/) | The display updates only on capture. Capture six counts, then add three more. The display still reads six. | 3 jumpers, 8 LED/resistor pairs |
| [Serial-input 8-bit PDM](examples/serial_pdm_8bit/) | Vary the fraction of high outputs with an 8-bit setting to dim an LED using pulse-density modulation (PDM). | 5 jumpers, 1 LED/resistor pair |

> **Hardware tests are pending.** The LED states and waveforms below are expected results. [Simulation and verification results](#results)

[Editable bio-sim C sources and build commands for the examples](examples/BIO_SIM_SOURCES.md)

<a id="environment"></a>

## Setup

- **Steps 1–3** use Windows PowerShell. Read the [setup and first-boot precautions](docs/SETUP_en.md#windows) first.
- **Step 4 and `bio2rtl build`** work best in [ISHI-kai WSL](docs/SETUP_en.md#ishi) with Xschem and the TR-1um libraries.
- **`bio2rtl spec` and `bio2rtl deploy`** also run in [standard Ubuntu on WSL](docs/SETUP_en.md#ubuntu).

<a id="get-files"></a>

Open PowerShell in your working directory and download the demos.

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
```

<a id="dabao"></a>

## 1. Test BIO on Dabao

Build one console for both demos. Its two test commands run on the Dabao main CPU. You can switch programs after releasing the pins with `test close`.

<a id="xous-console"></a>

### 1.1 Check out the verified Xous source

In PowerShell, run these commands alongside the bio2rtl checkout. The image signer uses the official release tags. Check the printed commit before building.

```powershell
git clone --branch fix/dabao-bio-upload --single-branch https://github.com/doraneko94/xous-core.git
cd xous-core
git fetch --tags https://github.com/betrusted-io/xous-core.git dev
git checkout --detach 13140b2150d0ebbfe246316aa3c80c115b2e9425
git rev-parse HEAD
```

In **File Explorer**, open [`bio2rtl/examples/dabao-console/replacement/`](examples/dabao-console/replacement/). Copy its **`apps-dabao` folder** into the **root of `xous-core`**, merge the folders and replace the matching file. This adds the CPU-driven signal sequences to the standard `test` command.

<a id="xous-build"></a>

### 1.2 Build Xous and install it on Dabao

Open PowerShell in `xous-core` and run the following command.

```powershell
cargo xtask dabao dabao-console
```

<a id="xous-flash"></a>

1. Remove all jumpers and LEDs. Hold **PROG** while connecting Dabao to your PC over USB.
2. From `xous-core/target/riscv32imac-unknown-xous-elf/release/`, drag **`loader.uf2`, `xous.uf2` and `apps.uf2`** together onto the **`BAOCHIP`** drive.
3. When the copy finishes, safely eject the drive. Leave USB connected and press **PROG**.

<a id="bio-loader"></a>

### Load the BIO program

Open PowerShell in **`bio2rtl`** for the remaining Windows commands. Install the [patched bio-loader](https://github.com/doraneko94/bio-loader/tree/65b53254c126c10c66263656139eb51b200167ed) once. If an upload is refused, the loader prints the device’s reason and exits. To update an older pipx installation, add `--force` after `install`.

```powershell
pipx install "git+https://github.com/doraneko94/bio-loader.git@65b53254c126c10c66263656139eb51b200167ed"
```

<a id="bio-upload"></a>

Find Dabao under **Ports (COM & LPT)** in Device Manager. Replace `COM7` below with its port. **For initial setup or a change of demo, leave the wires disconnected and load either the [counter](#demo-1-counter-with-capture-register) or [PDM](#demo-2-serial-input-pulse-density-modulator).**

For another run with the same wiring, add `--console` to the upload command. After `Reload complete` and `Console ready`, enter the [counter](#counter-commands) or [PDM](#pdm-commands) commands directly.

Locate the pins on the [Dabao pinout](https://baochip.github.io/dabao/pinout/). When wiring the LEDs, connect each output to a low-current LED’s anode through its own 2.2 kΩ resistor. Connect the cathode to GND.

<a id="demo-1-counter-with-capture-register"></a>

### A. Capture the counter value on the LEDs

Upload the [counter binary](examples/counter_capture_8bit/program.bin) from **PowerShell**.

```powershell
bio-loader --port COM7 --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

When `Reload complete` appears, unplug USB. Connect these three pairs on Dabao with jumpers.

| Signal | CPU output | BIO input |
|---|---|---|
| COUNT | PB5 | PB1 |
| CAPTURE | PC12 | PB2 |
| RESET | PB11 | PB3 |

Connect the LEDs as shown below. D0 is the least significant bit.

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 |
|---|---|---|---|---|---|---|---|---|
| BIO output | PC11 | PC10 | PC8 | PC7 | PC3 | PC2 | PC1 | PC0 |

Reconnect USB and open the Dabao console from **PowerShell**.

```powershell
bio-loader --port COM7 --console
```

<a id="counter-test"></a>

When you see `Console ready`, run this command in the **Dabao console** to reload the saved BIO program and pin settings.

```text
bio reload
```

Wait for **`BIO load successful`**, then enter the following commands one at a time.

<a id="counter-commands"></a>

| Command | Count | LED value (hex) | Lit LEDs |
|---|---:|---|---|
| `test counter reset` | 0 | `00` | None |
| `test counter count 6` | 6 | `00` | None |
| `test counter capture` | 6 | `06` | D1, D2 |
| `test counter count 3` | 9 | `06` | D1, D2 |
| `test counter capture` | 9 | `09` | D0, D3 |
| `test counter reset` | 0 | `00` | None |
| `test close` | — | — | — |

`test counter count` sends one pulse. **The LEDs still read `06` after three more pulses. The next `capture` updates them to `09`.** When `Released` appears, press Ctrl+C to return to PowerShell.

[Compare with the FPGA](#demo-fpga) · [Switch to PDM](#recovery) · [Wiring details](examples/counter_capture_8bit/README.md#pins)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

### B. Dim an LED with serial-input PDM

Upload the [serial PDM binary](examples/serial_pdm_8bit/program.bin) from **PowerShell**.

```powershell
bio-loader --port COM7 --code examples/serial_pdm_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PB11,PB12,PC0'
```

When `Reload complete` appears, unplug USB. Connect these five pairs with jumpers and the LED to **PC0 (PDM_OUT)**.

| Signal | CPU output | BIO input |
|---|---|---|
| DATA | PB5 | PB1 |
| SHIFT_CLK | PC12 | PB2 |
| LATCH | PB4 | PB3 |
| RESET_n | PC10 | PB11 |
| TICK | PC11 | PB12 |

Reconnect USB and open the Dabao console from **PowerShell**.

```powershell
bio-loader --port COM7 --console
```

<a id="pdm-test"></a>

When you see `Console ready`, run this command in the **Dabao console** to reload the saved BIO program and pin settings.

```text
bio reload
```

Wait for **`BIO load successful`**, then enter the following commands one at a time.

<a id="pdm-commands"></a>

```text
test serialpdm level 0
```

The first `level` shifts in all eight bits, latches the value and starts TICK automatically. Wait a few seconds between commands to compare the LED brightness.

| Command | High outputs per 256 ticks |
|---|---:|
| `test serialpdm level 64` | 64 |
| `test serialpdm level 128` | 128 |
| `test serialpdm level 192` | 192 |
| `test serialpdm level 255` | 255 |
| `test serialpdm level 0` | 0 |

To check the waveform, probe **PC11 (TICK)** and **PC0 (PDM_OUT)** together. At `level 128`, the output alternates between high and low on successive rising edges of TICK.

After the LED goes dark at level 0, stop TICK and release the host pins.

```text
test close
```

When `Released` appears, press Ctrl+C to return to PowerShell.

[Compare with the FPGA](#demo-fpga) · [Wiring details](examples/serial_pdm_8bit/README.md#pins)

`test serialpdm reset` clears the accumulated error and output. If TICK is running, it resumes at the current level.

<a id="recovery"></a>

When testing the BIO itself, confirm `BIO load successful` before interpreting the LEDs. See the [recovery steps](examples/dabao-console/README.md#restore) if reload fails.

The first signal command reserves the host GPIOs and sets their idle levels. Before you reload, change BIO settings, upload another program or disconnect, wait for `test close` to succeed. Ctrl+C alone leaves the pins reserved on Dabao.

**Only when switching demos**  After `test close` succeeds, unplug USB and remove all jumpers and LEDs. Reconnect USB and [load the next BIO program](#bio-upload). Both demos use the same UF2 files. [Troubleshooting and recovery](examples/dabao-console/README.md#restore)

<a id="demo-fpga"></a>

## 2. Load the FPGA and compare its outputs with Dabao

Keep the BIO program from step 1 on Dabao. Load the circuit generated from that program onto an ULX3S 85K.

### Share the test signals

1. After `test close`, power off both boards. Keep the jumpers and LEDs on Dabao in place.
2. Connect Dabao GND to ULX3S J1-4 (GND). On v3.0.8 and v3.1.8, the square pad marks J1 pin 1.
3. Branch the signals for your demo as shown below. **Keep the FPGA signal branches disconnected until programming is complete.** Power each board from its own USB port. Keep power rails and outputs separate. Never drive an unpowered board.

| Dabao CPU output | Counter → ULX3S | PDM → ULX3S |
|---|---|---|
| PB5 | COUNT → J1-6 | DATA → J1-6 |
| PC12 | CAPTURE → J1-8 | SHIFT_CLK → J1-8 |
| PB11 | RESET → J1-7 | — |
| PB4 | — | LATCH → J1-7 |
| PC10 | — | RESET_n → J1-10 |
| PC11 | — | TICK → J1-9 |

### Program the ULX3S

[Set up openFPGALoader for Windows](docs/SETUP_en.md#programmer). Connect the FTDI USB port on the ULX3S and check detection with `openFPGALoader -b ulx3s --detect`. Run **only the command for the demo from step 1**.

**Counter**

```powershell
openFPGALoader -b ulx3s -m examples/counter_capture_8bit/fpga/top.bit
```

**PDM**

```powershell
openFPGALoader -b ulx3s -m examples/serial_pdm_8bit/fpga/top.bit
```

The `-m` option writes volatile SRAM. **Keep the ULX3S powered** while starting Dabao. A power cycle erases the image. With both boards powered, close the prepared signal jumpers before starting the test.

<a id="compare"></a>

### Repeat this comparison for the FPGA and the discrete circuit

For FPGA or discrete IC testing alone, open the console and go straight to the [counter](#counter-commands) or [PDM](#pdm-commands) commands. The host generates the signals even with no BIO program loaded. To compare against the BIO as well, reload it as shown below.

In PowerShell, replace `COM7` with the port assigned to Dabao.

```powershell
bio-loader --port COM7 --console
```

When you see `Console ready`, run this command in the **Dabao console** to reload the saved BIO program and pin settings.

```text
bio reload
```

Wait for **`BIO load successful`**, then follow the link for your demo in the table below. Repeat the signal commands, then release the pins with `test close`. Observe the outputs on Dabao and the comparison circuit separately.

| Commands | FPGA output | IC output in step 3 | Expected result |
|---|---|---|---|
| [Counter sequence](#counter-commands) | LED0–7 | U2 pins 2, 5, 6, 9, 12, 15, 16, 19 (D0 first) | From reset, read `00 → 00 → 06 → 06 → 09 → 00`. The three additional pulses leave the display unchanged until CAPTURE. |
| [PDM sequence](#pdm-commands) | LED0 | U5 pin 2 | At `level 128` the output alternates high and low. At a fixed level, the high count over 256 ticks equals that level. |

LED brightness gives a qualitative PDM check. To count highs, record TICK and the output waveforms together. Compare settled values after each rising edge.

<a id="demo-ic"></a>

## 3. Build the discrete circuit and compare it with Dabao

<a id="reports"></a>

### Check the parts selected by bio2spec

Open the report for your demo in a browser.

- Counter — `examples/counter_capture_8bit/report/report.html`
- PDM — `examples/serial_pdm_8bit/report/report.html`

Under **Discrete IC solutions**, open a whole-circuit candidate and expand **Physical wiring diagram** to see the pin numbers. The counter uses three ICs to count pulses (F1), capture the count (F2) and invert the reset signal.

![The counter increments on GPIO1 falling edges. A GPIO2 rising edge copies the count to the eight output pins.](examples/counter_capture_8bit/report/architecture.svg)

GPIO1, GPIO2 and GPIO3 in the diagram correspond to Dabao PB1 (COUNT), PB2 (CAPTURE) and PB3 (RESET).

### Wire the circuit with the power off

Finish the console test, power off both boards and disconnect the ULX3S. Leave the Dabao jumpers and LEDs in place. **Use the pinout links in the table for assembly.** The PDM wiring uses Toshiba parts in place of the SN74HC595N and SN74HC175N in the report.

| Demo | Parts used in the wiring table | Timing condition |
|---|---|---|
| [Counter pinout](examples/counter_capture_8bit/wiring.md) | One each of SN74HC393N, SN74HC273N and SN74HC04N | Allow the count to propagate to the upper bits before CAPTURE. |
| [PDM pinout](examples/serial_pdm_8bit/wiring.md) | One each of TC74HC595AP(F), SN74HC273N and TC74HC175AP(F), plus two CD74HC283E | Shift eight bits before LATCH. Let both adders settle before TICK. |

1. Supply 3.3 V to each IC with 100 nF across its supply pins. Connect the circuit ground to Dabao GND. Keep separate 3.3 V supplies isolated from each other.
2. Branch the CPU outputs as shown in the [counter](examples/counter_capture_8bit/README.md#pins) or [PDM](examples/serial_pdm_8bit/README.md#pins) table. For the counter, PB5 drives COUNT on both PB1 and U1 pin 1.
3. Use one 10 kΩ resistor per input. Pull COUNT up to 3.3 V and CAPTURE and RESET down to GND. For PDM, pull all five inputs down to GND. Use separate LED/resistor pairs or probes on the IC outputs. Keep the IC outputs separate from the BIO outputs.
4. **Leave NC pins open. PDM U5 (TC74HC175AP) pin 10 is an output. Do not ground it.**

### Repeat the test from step 2

Power both Dabao and the IC circuit and repeat the [comparison in step 2](#compare). As before, run `bio reload` and wait for `BIO load successful` before sending test signals. Once `test close` succeeds, power down and remove the wires.

<a id="demo-asic"></a>

## 4. View the TR-1um schematic in Xschem

Use **Bash in [ISHI-kai WSL](docs/SETUP_en.md#ishi)** to open the included schematic. Compare the separate ICs from step 3 with the standard cells on a single chip.

1. [Clone the submission](#get-files) in WSL, then run `cd bio2rtl`.
2. [Locate Xschem and the TR-1um libraries](docs/SETUP_en.md#pdk).
3. Run the commands below for the counter. For PDM, change the first line to `NAME=serial_pdm_8bit`.

```bash
NAME=counter_capture_8bit
SRC="examples/$NAME/asic/xschem"
SHEET="${NAME}_core.sch"
VIEW="$(mktemp -d)" &&
cp "$SRC/$SHEET" "$SRC/xschemrc.bio2rtl" "$VIEW/" &&
bash examples/prepare_demo_xschem.sh "$VIEW" &&
(cd "$VIEW" && xschem --rcfile xschemrc.bio2rtl "$SHEET")
```

| Schematic | Inputs to locate | Outputs to locate |
|---|---|---|
| [counter_capture_8bit_core.sch](examples/counter_capture_8bit/asic/xschem/counter_capture_8bit_core.sch) | `COUNT`, `CAPTURE`, `FUNCTION_RESET` | Captured value `D0_O`–`D7_O` and output enables `D0_OE`–`D7_OE` |
| [serial_pdm_8bit_core.sch](examples/serial_pdm_8bit/asic/xschem/serial_pdm_8bit_core.sch) | `DATA`, `SHIFT_CLK`, `LATCH`, `RESET_n`, `TICK` | Output value `PDM_OUT_O` and enable `PDM_OUT_OE` |

TR-1um layouts are complete for the [divide-by-four clock divider](examples/clock_divider_by4/) and the [2-bit I²C GPIO expander](examples/i2c_gpio_2bit/).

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

- **Proved** for the timed circuits — mapping machine code to logic (L1), internal state updates (L2) and external behavior after initialization (L3). The [core generated without a configuration](docs/REBUILD.md#portable-rtl) carries no such timing proof.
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

[UF2 build records](examples/dabao-console/README.md#build-verification) · [Preflight tests](docs/practical/preflight.md) · [Demo RTL and reproduction steps](docs/practical/listing-cli.md) · [Report checks](docs/report-design/corrections/README.md) · [Results for 31 BIO images](docs/qualification/README.md)

<a id="rebuild"></a>
<a id="demo-bio2spec"></a>
<a id="portable-rtl"></a>
<a id="project-settings"></a>

## Generate a report or circuit from your own BIO program

[Install the CLI](docs/SETUP_en.md#install-cli) in **WSL Bash**. For a first run, copy [counter.dis](examples/counter_capture_8bit/counter.dis) into an empty working directory and run either or both commands there.

```bash
bio2rtl spec counter.dis
bio2rtl deploy counter.dis
```

- `spec` writes the functional diagram and part choices to `build/counter/spec/report.html`.
- `deploy` writes portable RTL to `build/counter/deploy/core.sv`. Programming an FPGA requires a bitstream such as `top.bit` after connecting board clocks and pins, synthesizing the design, and placing and routing it.

For both demos a `.dis` file is sufficient for analysis and portable RTL. For your own program, include the linked machine code and instructions in the listing. Portable RTL generation requires periodic GPIO sampling and a state update the tool can extract for each interval. Verifying sampling times also requires the clock, divider and timing evidence.

[Demo inputs and outputs](docs/REBUILD.md#files) · [Read the report](docs/REBUILD.md#report) · [Project settings](docs/REBUILD.md#project-settings) · [Reproduce simulation, FPGA and TR-1um results](docs/REBUILD.md#rebuild)

[CLI reference](docs/CLI.md) · [Part selection](docs/BIO2SPEC_ALLOCATION.md) · [MCU examples](docs/BIO2SPEC_PRODUCTION.md) · [CPU service estimates and linked checks](docs/BIO2SPEC_OFFLINE_CPU.md) · [Timing checks](docs/io-timing/README.md) · [Previous submission’s divider and I²C bench guide](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README.md#demo-fpga) · [Apache-2.0](LICENSE)
