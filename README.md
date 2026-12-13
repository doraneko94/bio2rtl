# bio2rtl — Baochip Hackathon 2026

[日本語](README_ja.md) · [Setup](#environment) · [1. Dabao](#dabao) · [2. FPGA](#demo-fpga) · [3. Discrete ICs](#demo-ic) · [4. TR-1um](#demo-asic) · [Results](#results) · [Rebuild](#rebuild)

**bio2rtl turns a Baochip BIO program into logic for an FPGA or ASIC.** BIO is a programmable I/O engine that runs independently of the main CPU. The built-in **bio2spec** analysis (`bio2rtl spec`) also uses the machine code to identify discrete IC combinations and microcontrollers that could meet the pin and processing requirements.

**Start with the counter** to see each change on the LEDs. Follow one design through all four steps. Run it on Dabao, then use Dabao to drive the FPGA and the discrete circuit in turn. Compare each output with BIO. Finally, open the TR-1um standard-cell schematic in Xschem.

| Demo | What to observe | For Dabao alone |
|---|---|---|
| [8-bit counter with capture](examples/counter_capture_8bit/) | The display updates only on capture. Capture six counts, then add three more. The display still reads six. | 3 jumpers, 8 LED/resistor pairs |
| [Serial-input 8-bit PDM](examples/serial_pdm_8bit/) | Vary the fraction of high outputs with an 8-bit setting to dim an LED using pulse-density modulation (PDM). | 5 jumpers, 1 LED/resistor pair |

> **Hardware status**  Both demos have simulation results and generated circuits. Tests on Dabao, ULX3S and discrete ICs are pending. The LED states and waveforms below are expected results. [Verification scope](#results)

<a id="environment"></a>

## Tools and demo files

- **Steps 1–3 use Windows PowerShell.** Build Xous with a console that drives the test signals on Dabao. The repository includes the BIO binaries, FPGA bitstreams and discrete IC wiring tables.
- **For step 4 we recommend [ISHI-kai WSL](docs/SETUP_en.md#ishi)** with Xschem and the TR-1um process design kit (PDK). This environment also works well for generating circuits with `bio2rtl build`.
- [Standard Ubuntu on WSL](docs/SETUP_en.md#ubuntu) is sufficient for analysis and portable RTL generation. The ISHI-kai distribution can run those commands too. You only need one distribution.

<a id="get-files"></a>

[Set up the Windows tools](docs/SETUP_en.md#windows), then clone the submission branch in **PowerShell**. Run the remaining PowerShell commands from the `bio2rtl` repository root.

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

For an existing checkout, check that `git branch --show-current` prints `submission/hackathon-2026`. Save local work before updating with `git pull --ff-only`. The [submission ZIP](https://github.com/doraneko94/bio2rtl/archive/refs/heads/submission/hackathon-2026.zip) also includes the binaries and schematics.

<a id="dabao"></a>

## 1. Run the BIO program on Dabao

A single Dabao generates the test signals and runs the BIO program. Its main CPU and BIO run separate programs, so you load them in two stages.

1. **Set up the main CPU to drive the signals.** Add `test counter` or `test serialpdm` to the Xous console. Build Xous and copy three UF2 files to the `BAOCHIP` USB drive.
2. **Load BIO to read the signals and drive the LEDs.** Boot Dabao normally and send the demo’s `program.bin` over USB serial using `bio-loader` on Windows.

**Leave the board unwired until both stages are complete.** Power down and disconnect jumpers, LEDs and external circuits. Do this when switching demos too. Dabao pin 27 drives RESET for the counter and receives RESET_n for PDM.

<a id="xous-console"></a>

### 1.1 Add the demo command to the dabao-console `test` menu

The [original test.rs](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/test.rs) in `xous-core` has no command for either demo. Replace it with the version for your demo and add the Rust file that drives the GPIO pins. Both go in `xous-core/apps-dabao/dabao-console/src/cmds/`.

| Demo | Replace | Add | New console command |
|---|---|---|---|
| Counter | [test.rs](examples/counter_capture_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs) | [counter.rs](examples/counter_capture_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/counter.rs) | `test counter` |
| PDM | [test.rs](examples/serial_pdm_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs) | [serialpdm.rs](examples/serial_pdm_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs) | `test serialpdm` |

Start **Windows PowerShell** at the root of `bio2rtl`. The current submission builds one demo per console. Run only the block for your chosen demo. Keep this PowerShell session open for the remaining steps.

**Counter**

```powershell
$Demo = 'counter_capture_8bit'
$Module = 'counter.rs'
```

**PDM**

```powershell
$Demo = 'serial_pdm_8bit'
$Module = 'serialpdm.rs'
```

**Both demos use the commands below.** Clone a separate copy of `xous-core` into the Windows temporary directory and copy in the two files from the table. This leaves any existing Xous checkout untouched.

```powershell
$Work = Join-Path $env:TEMP ("xous-" + [guid]::NewGuid())
git clone https://github.com/doraneko94/xous-core.git $Work
if ($LASTEXITCODE) { throw "Xous clone failed" }
git -C $Work checkout --detach 3fb952f0f81d83ed8dd44f57a6a68ec42f298578
if ($LASTEXITCODE) { throw "Xous checkout failed" }

$Rel = 'apps-dabao/dabao-console/src/cmds'
$Src = "examples/$Demo/dabao-console/replacement/$Rel"
$Dst = Join-Path $Work $Rel
Copy-Item -LiteralPath "$Src/test.rs", "$Src/$Module" -Destination $Dst -ErrorAction Stop
git -C $Work status --short -- $Rel
```

Check that Git marks `test.rs` with `M` and the selected `counter.rs` or `serialpdm.rs` with `??`.

<a id="xous-build"></a>

### 1.2 Build Xous and locate the three UF2 files

Run the next block in the same PowerShell window. It builds in `$Work` and returns to `bio2rtl`. On the first build, follow the [toolchain installation instructions](docs/SETUP_en.md#windows) if prompted.

```powershell
Push-Location -LiteralPath $Work -ErrorAction Stop
try {
    cargo xtask dabao dabao-console
    if ($LASTEXITCODE) { throw "Xous build failed" }
} finally {
    Pop-Location
}
```

After a successful build, look in `target/riscv32imac-unknown-xous-elf/release/` inside the Xous checkout. The following commands list the three file sizes and open the output directory in File Explorer.

```powershell
$Release = Join-Path $Work 'target/riscv32imac-unknown-xous-elf/release'
Get-Item -LiteralPath "$Release/loader.uf2", "$Release/xous.uf2", "$Release/apps.uf2" -ErrorAction Stop |
    Select-Object Name, Length
explorer.exe $Release
```

| File | Destination in Dabao’s nonvolatile RRAM | Role |
|---|---|---|
| `loader.uf2` | Xous loader region | Starts the Xous kernel |
| `xous.uf2` | Kernel region | Runs the Xous kernel and core services including USB |
| `apps.uf2` | Application region | Runs the `dabao-console` modified in step 1.1 |

[Each UF2 encodes its destination address](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/tools/src/sign_image.rs#L554-L569). The Xous loader in `loader.uf2` is separate from `boot1`, which handles USB programming. This procedure leaves `boot1` in place.

<a id="xous-flash"></a>

### 1.3 Flash all three UF2 files to Dabao

> **Before flashing**, use a board intended for development. [Xous documents](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md#L83-L93) that the first boot of a developer-signed image erases factory secrets and irreversibly marks the chip as a development device. Restoring the previous UF2 files cannot undo this change.

To restore a previous setup later, keep its matching UF2 files, BIO binary, pin list and Quantum frequency on your PC. The `BAOCHIP` drive is a programming interface. It does not provide a backup of the installed firmware.

1. With the signal wires disconnected, hold **PROG** while connecting Dabao to the PC with a USB data cable. Release the button when the **BAOCHIP** drive appears in File Explorer.
2. Select **`loader.uf2`, `xous.uf2` and `apps.uf2`** in the folder opened in step 1.2. Copy all three to the root of `BAOCHIP`. Use files from this single build. Stop if any file is missing or the copy fails.
3. Wait for copying to finish and safely eject the drive in Windows. Keep USB connected and press **PROG** again to start Xous. The next stage uses the USB serial COM port.

The [Xous instructions](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md#L8-L14) allow an `apps.uf2`-only update on subsequent builds if you know the installed loader and kernel are unchanged. Use all three files for the initial installation or when in doubt.

<a id="bio-loader"></a>

### 1.4 Check the console over USB serial

Dabao should now be running Xous. Use [this version of bio-loader](https://github.com/doraneko94/bio-loader/tree/d8ab3c70cd82f07390c69fab6192cf5c5fc69a35) on Windows so that the console displays replies that arrive together. Use the first block for a new installation or the second to replace another version installed by pipx.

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

Close other serial terminals. Run this command in PowerShell and identify the Dabao port under **Ports (COM & LPT)** in Device Manager.

```powershell
[IO.Ports.SerialPort]::GetPortNames()
```

Replace `COM7` with the port you identified.

```powershell
$Port = 'COM7'
bio-loader --port $Port --console
```

At `Console ready`, enter `test` at the **Dabao console** prompt. Look for `test counter` or `test serialpdm`, according to the demo you built. If the command is missing, check the files selected in [step 1.1](#xous-console) and the `apps.uf2` you flashed. **Press Ctrl+C at the prompt to return to PowerShell** before continuing.

<a id="bio-upload"></a>

### 1.5 Load the BIO program, wire the board and test it

The `program.bin` supplied by `bio2rtl` contains **BIO machine code**. Keep it off the `BAOCHIP` drive. From PowerShell, use `bio-loader` to send it over the COM port. The [BIO loader on Dabao](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs#L150-L248) loads the code into BIO instruction memory and starts the core. It reloads the saved program, pins and frequency on the next boot.

**Upload with the signal wires disconnected, power down to wire the board, then reconnect USB to run the test.** The 50 kHz setting requests a 20 µs BIO sampling interval. PDM uses a separate target frequency for TICK.

The tables use **[physical pin numbers on Dabao](https://baochip.github.io/dabao/pinout/)**. View the front of the board with USB at the top. For each low-current LED, connect the output through a 2.2 kΩ resistor to the anode and connect the cathode to GND (pin 33). The aggregate current limit across pins is unverified. Use high-impedance probes to reduce the load.

**Follow only your chosen demo.** [Counter](#demo-1-counter-with-capture-register) or [PDM](#demo-2-serial-input-pulse-density-modulator)

<a id="demo-1-counter-with-capture-register"></a>

#### A. Counter upload, wiring and test

The [BIO program](examples/counter_capture_8bit/program.S) increments on each falling edge of COUNT and saves the current byte on a rising edge of CAPTURE. The LEDs display the saved byte. A high RESET clears both the count and the saved value.

In **Windows PowerShell**, send the [160-byte counter binary](examples/counter_capture_8bit/program.bin), pin list and sampling frequency to Dabao.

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

<a id="counter-test"></a>

**Dabao console.** At `Console ready`, enter the commands below one at a time.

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

[2. FPGA](#demo-fpga) · [3. Discrete ICs](#demo-ic) · [4. TR-1um](#demo-asic) · [Pin details](examples/counter_capture_8bit/README.md#pins) · [Troubleshooting and recovery](#recovery)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

#### B. PDM upload, wiring and test

The [BIO program](examples/serial_pdm_8bit/program.S) shifts in a byte most significant bit first. A rising LATCH edge commits the new level. Each rising TICK adds that level to the previous eight-bit remainder. A sum of 256 or more sets the output high. The low eight bits become the next remainder.

In **Windows PowerShell**, send the [172-byte PDM binary](examples/serial_pdm_8bit/program.bin), pin list and sampling frequency to Dabao. Keep all counter wiring disconnected.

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

<a id="pdm-test"></a>

**Dabao console.** At `Console ready`, enter the following commands in order. The console enables `start` once you have set a level and reset the circuit.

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

After `Host pads released`, press Ctrl+C at the prompt.

[2. FPGA](#demo-fpga) · [3. Discrete ICs](#demo-ic) · [4. TR-1um](#demo-asic) · [Pin details](examples/serial_pdm_8bit/README.md#pins)

<a id="recovery"></a>

<details>
<summary>Console troubleshooting and recovery</summary>

| Symptom | Action |
|---|---|
| No COM port | The `BAOCHIP` drive indicates programming mode. Reboot into run mode, check the port again and close competing terminals. |
| The console only prints usage | Enter `test` and look for `counter` or `serialpdm`. If the wrong demo appears, [switch the console and BIO program](#dabao). Otherwise check the subcommand and its arguments. |
| No response after a command | The command may have taken effect. Repeating `count` could add extra pulses. Check the signals, reset and repeat from a known state. |
| `Host pads unavailable` | Check for SD, QSPI, I²C or other users of the same pins. Resolve the conflict before continuing. |
| `Host pad release failed` | Retry the same demo’s `close` command until release succeeds, then exit the terminal. |

**Switching demos.** Finish with `close` and confirm that the host pins were released. Press Ctrl+C, power down and remove the wiring. The current demos have separate console builds. Choose the other demo in [step 1.1](#xous-console), update Xous and upload its BIO program.

**Restoring the previous setup.** Power down, disconnect the test wiring and follow [step 1.3](#xous-flash) with your saved set of UF2 files. Reload the previous BIO program using its original transfer method, pins and frequency.

</details>

<a id="demo-fpga"></a>

## 2. Load the FPGA and compare its outputs with Dabao

Use **Windows PowerShell** to load the selected demo’s `fpga/top.bit` onto an ULX3S 85K. The bitstream includes logic generated from BIO machine code and the board connections for the clock and LEDs. Keep the Xous installation and BIO program from step 1 on Dabao.

### Share the test signals

1. Finish the `close` command in step 1 and power down both boards. Leave the jumpers from the Dabao host outputs to the BIO inputs and the Dabao LEDs in place.
2. On ULX3S v3.0.8 or v3.1.8, the square pad marks J1 pin 1. Connect Dabao pin 33 to J1-4 (GND).
3. Branch the host outputs as shown below. **Leave the signal branches to the FPGA open at jumpers or switches until programming is complete.** Power each board from its own USB port. Keep power rails and outputs separate. Never drive an unpowered board.

| Demo | Dabao host output → ULX3S input | Observe |
|---|---|---|
| Counter | COUNT 35 → J1-6, CAPTURE 2 → J1-8, RESET 27 → J1-7 | LEDs 0–7 correspond to D0–D7 |
| PDM | DATA 35 → J1-6, SHIFT_CLK 2 → J1-8, LATCH 34 → J1-7, RESET_n 5 → J1-10, TICK 4 → J1-9 | LED0 shows PDM_OUT |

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

Check the Dabao COM port in Windows PowerShell. Update `$Port` if necessary and reconnect.

```powershell
bio-loader --port $Port --console
```

At `Console ready`, repeat the linked sequence from `init` through `close`. Observe the Dabao and comparison outputs separately.

| Commands | FPGA output | IC output in step 3 | Expected result |
|---|---|---|---|
| [Counter sequence](#counter-test) | LED0–7 | U2 pins 2, 5, 6, 9, 12, 15, 16, 19 (D0 first) | From reset, read `00 → 00 → 06 → 06 → 09 → 00`. The three additional pulses leave the display unchanged until CAPTURE. |
| [PDM sequence](#pdm-test) | LED0 | U5 pin 2 | At `level 128` the output alternates high and low. At a fixed level, the high count over 256 ticks equals that level. |

LED brightness gives a qualitative PDM check. To count highs, record TICK and the output waveforms together. Compare settled values after each rising edge.

<a id="demo-ic"></a>

## 3. Build the discrete circuit and compare it with Dabao

<a id="reports"></a>

### Check the parts selected by bio2spec

In **Windows PowerShell**, run the first line for the counter or the second for PDM. If your default HTML application is an editor, open the listed `report.html` in a browser to view the precomputed `bio2rtl spec` report.

```powershell
Start-Process .\examples\counter_capture_8bit\report\report.html
Start-Process .\examples\serial_pdm_8bit\report\report.html
```

Under **Discrete IC solutions**, open a whole-circuit candidate and expand **Physical wiring diagram** to see the pin numbers. The counter uses three ICs to count pulses (F1), capture the count (F2) and invert the reset signal.

![The counter increments on GPIO1 falling edges. A GPIO2 rising edge copies the count to the eight output pins.](examples/counter_capture_8bit/report/architecture.svg)

**Reading the counter diagram**  The display stays unchanged until GPIO2 rises, even if more pulses arrive on GPIO1. A high level on GPIO3 clears both registers.

### Wire the circuit with the power off

Finish the console test, power off both boards and disconnect the ULX3S. Leave the Dabao jumpers and LEDs in place. **Use the pinout links in the table for assembly.** The PDM wiring uses Toshiba parts in place of the SN74HC595N and SN74HC175N in the report.

| Demo | Parts used in the wiring table | Timing condition |
|---|---|---|
| [Counter pinout](examples/counter_capture_8bit/wiring.md) | One each of SN74HC393N, SN74HC273N and SN74HC04N | Allow the count to propagate to the upper bits before CAPTURE. |
| [PDM pinout](examples/serial_pdm_8bit/wiring.md) | One each of TC74HC595AP(F), SN74HC273N and TC74HC175AP(F), plus two CD74HC283E | Shift eight bits before LATCH. Let both adders settle before TICK. |

1. Supply 3.3 V to each IC with 100 nF across its supply pins. Connect the circuit ground to Dabao pin 33. Keep separate 3.3 V supplies isolated from each other.
2. Match host outputs to IC pins using the [counter](examples/counter_capture_8bit/README.md#pins) or [PDM](examples/serial_pdm_8bit/README.md#pins) table. For example, COUNT on Dabao pin 35 drives both BIO input pin 29 and U1 pin 1.
3. Use one 10 kΩ resistor per input. Pull COUNT up to 3.3 V and CAPTURE and RESET down to GND. For PDM, pull all five inputs down to GND. Use separate LED/resistor pairs or probes on the IC outputs. Keep the IC outputs separate from the BIO outputs.
4. **Leave NC pins open. PDM U5 (TC74HC175AP) pin 10 is an output. Do not ground it.**

### Repeat the test from step 2

Power both circuits without driving any unpowered input. Repeat the [comparison sequence](#compare). The ICs require no programming. Finish with `close` to release the host pins, then power down before removing the wires. [Restore the original application and BIO](#recovery).

BIO and the FPGA sample periodically. The discrete circuits react directly to pin edges. Separate counter events by at least 10 ms. BIO saves the incremented value if COUNT and CAPTURE occur in the same sample. The discrete circuit has no such guarantee for simultaneous edges.

<a id="demo-asic"></a>

## 4. View the TR-1um schematic in Xschem

Switch to **Bash in [ISHI-kai WSL](docs/SETUP_en.md#ishi)**. Compare the discrete design from step 3 with the standard cells generated by `bio2rtl build` for a single chip. The repository includes the schematics (`.sch`), so viewing them requires neither Rust nor synthesis tools.

1. If you do not have a WSL checkout, run `cd ~` and repeat the [clone commands](#get-files) in WSL. Check that `git rev-parse --short HEAD` matches the Windows checkout.
2. From the WSL repository root, [locate Xschem and the TR-1um PDK](docs/SETUP_en.md#pdk). The guide includes a download command if the PDK is missing.
3. The block below opens the counter. For PDM, change the first line to `NAME=serial_pdm_8bit`. It copies the drawing and its settings to a temporary directory, links the PDK libraries there and opens Xschem.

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

**Schematic and layout status.** The two demo sheets show standard cells and their connections. Physical layout is complete for two other TR-1um examples, the [divide-by-four clock divider](examples/clock_divider_by4/) and the [2-bit I²C GPIO expander](examples/i2c_gpio_2bit/). The links point to their BIO programs and design notes.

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

[apps.uf2 hashes and preflight tests](docs/practical/preflight.md) · [Demo RTL and reproduction steps](docs/practical/listing-cli.md) · [Report checks](docs/report-design/corrections/README.md) · [Results for 31 BIO images](docs/qualification/README.md)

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
