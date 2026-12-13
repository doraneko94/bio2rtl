# bio2rtl — Baochip Hackathon 2026

[日本語](README_ja.md) · [Setup](#environment) · [1. Dabao](#dabao) · [2. FPGA](#demo-fpga) · [3. Discrete ICs](#demo-ic) · [4. TR-1um](#demo-asic) · [Results](#results) · [Rebuild](#rebuild)

**bio2rtl turns a Baochip BIO program into logic for an FPGA or ASIC.** BIO is a programmable I/O engine that runs independently of the main CPU. The built-in **bio2spec** analysis (`bio2rtl spec`) also uses the machine code to identify discrete IC combinations and microcontrollers that could meet the pin and processing requirements.

Start with the [counter](examples/counter_capture_8bit/) to see how a falling edge and a capture register become a three-IC circuit. The [serial PDM](examples/serial_pdm_8bit/) combines an independently latched setting with a feedback accumulator. Both binaries can be uploaded using the tools below. Their GPIO waveforms can be exercised in simulation. Physical LED comparisons require a separate source of input signals. [Verification results](#results)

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

Both demos use the same general-purpose Dabao console. The verified sources are the heads submitted in [Xous PR #1038](https://github.com/betrusted-io/xous-core/pull/1038) and [bio-loader PR #1](https://github.com/baochip/bio-loader/pull/1).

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

Find Dabao under **Ports (COM & LPT)** in Device Manager. Replace `COM7` below with its port. **Leave the wires disconnected and load either the [counter](#demo-1-counter-with-capture-register) or [PDM](#demo-2-serial-input-pulse-density-modulator).**

Locate the pins on the [Dabao pinout](https://baochip.github.io/dabao/pinout/). When wiring the LEDs, connect each output to a low-current LED’s anode through its own 2.2 kΩ resistor. Connect the cathode to GND.

<a id="demo-1-counter-with-capture-register"></a>

### A. Capture the counter value on the LEDs

Upload the [counter binary](examples/counter_capture_8bit/program.bin) from **PowerShell**.

```powershell
bio-loader --port COM7 --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

<a id="counter-test"></a>

The three BIO inputs are PB1 (COUNT), PB2 (CAPTURE) and PB3 (active-high RESET). After upload, open the console with `bio-loader --port COM7 --console` and enter `ver xous` to query the firmware. The console has no command that produces the three input waveforms.

With a suitable source, reset, count six falling edges, capture, count three more, capture again and reset. After settling, D7…D0 should read **00 → 00 → 06 → 06 → 09 → 00**. D0…D7 are PC0, PC1, PC2, PC3, PC7, PC8, PC10 and PC11. [Pin assignments](examples/counter_capture_8bit/README.md#pins)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

### B. Dim an LED with serial-input PDM

Upload the [serial PDM binary](examples/serial_pdm_8bit/program.bin) from **PowerShell**.

```powershell
bio-loader --port COM7 --code examples/serial_pdm_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PB11,PB12,PC0'
```

<a id="pdm-test"></a>

DATA, SHIFT_CLK, LATCH, RESET_n and TICK are PB1, PB2, PB3, PB11 and PB12 respectively. Observe PDM_OUT on PC0. Hold reset low, shift eight bits MSB first, latch the setting, release reset and then supply rising TICK edges. At levels 0, 64, 128, 192 and 255, the expected high counts per 256 ticks are 0, 64, 128, 192 and 255. Stopping TICK holds the last output. Reset clears it. The 50 kHz Quantum controls input sampling; a separate signal must drive TICK. [Pin assignments and timing](examples/serial_pdm_8bit/README.md#pins)

<a id="recovery"></a>

To switch programs, stop the signal source, disconnect the wiring with power off, reconnect USB and upload the next image with its matching pin list. An uncertain completion reply requires repeating the whole upload. [Loader recovery and verified build](examples/dabao-console/README.md#restore)

<a id="demo-fpga"></a>

## 2. Load the FPGA and compare its outputs with Dabao

Keep the BIO program from step 1 on Dabao. Load the circuit generated from that program onto an ULX3S 85K.

### Prepare the inputs

A common external source can feed the BIO and FPGA input pins in the [counter](examples/counter_capture_8bit/README.md#pins) and [PDM](examples/serial_pdm_8bit/README.md#pins) tables. The console configures BIO pads and FIFOs. It supplies none of these test waveforms. With power off, connect grounds (ULX3S J1-4). Keep separate supply rails and all outputs isolated. Connect the signal branches only after both targets are programmed and powered.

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

Apply the [counter](#counter-test) or [PDM](#pdm-test) sequence to each target and observe the settled outputs independently. The counter drives FPGA LED0–7; the PDM drives LED0. On the IC circuits, observe the register outputs on U2 for the counter and U5 pin 2 for PDM. A suitable source and physical comparison are pending. [Assessment and alternatives](examples/dabao-console/README.md)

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

Power off both boards and disconnect the ULX3S. **Use the pinout links in the table for assembly.** The PDM wiring uses Toshiba parts in place of the SN74HC595N and SN74HC175N in the report.

| Demo | Parts used in the wiring table | Timing condition |
|---|---|---|
| [Counter pinout](examples/counter_capture_8bit/wiring.md) | One each of SN74HC393N, SN74HC273N and SN74HC04N | Allow the count to propagate to the upper bits before CAPTURE. |
| [PDM pinout](examples/serial_pdm_8bit/wiring.md) | One each of TC74HC595AP(F), SN74HC273N and TC74HC175AP(F), plus two CD74HC283E | Shift eight bits before LATCH. Let both adders settle before TICK. |

1. Supply 3.3 V to each IC with 100 nF across its supply pins. Connect the circuit ground to Dabao GND. Keep separate 3.3 V supplies isolated from each other.
2. Branch the external source as shown in the [counter](examples/counter_capture_8bit/README.md#pins) or [PDM](examples/serial_pdm_8bit/README.md#pins) table. For the counter, the COUNT signal goes to both PB1 and U1 pin 1.
3. Use one 10 kΩ resistor per input. Pull COUNT up to 3.3 V and CAPTURE and RESET down to GND. For PDM, pull all five inputs down to GND. Use separate LED/resistor pairs or probes on the IC outputs. Keep the IC outputs separate from the BIO outputs.
4. **Leave NC pins open. PDM U5 (TC74HC175AP) pin 10 is an output. Do not ground it.**

### Repeat the test from step 2

Power both circuits before driving any inputs. Repeat the [comparison sequence](#compare). Stop the signal source and power down before removing the wires.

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

[CLI reference](docs/CLI.md) · [Part selection](docs/BIO2SPEC_ALLOCATION.md) · [MCU examples](docs/BIO2SPEC_PRODUCTION.md) · [Timing checks](docs/io-timing/README.md) · [Previous submission’s divider and I²C bench guide](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README.md#demo-fpga) · [Apache-2.0](LICENSE)
