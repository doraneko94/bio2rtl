# bio2rtl — Baochip Hackathon 2026

[日本語](README_ja.md)

**bio2rtl turns a program you run on Baochip’s BIO into SystemVerilog for an FPGA or a TR-1um standard-cell circuit.** The BIO is a programmable I/O engine that reads and drives pins independently of the main CPU. **bio2spec** (`bio2rtl spec`) analyzes the same machine code to identify functions and pins, then suggests **combinations of off-the-shelf ICs or suitable microcontrollers**.

The demo below shows how to use bio2rtl to move a working BIO program to other hardware.

## Demo video

[Watch the 8-bit counter demo on YouTube](https://www.youtube.com/watch?v=G8dgRv0rvxQ)

Our Dabao Hackathon submission walks through the 8-bit counter demo on real hardware.

## Demo — Display an 8-bit counter value on eight LEDs

Send six COUNT pulses, then a CAPTURE pulse. The LEDs show 6. Send three more COUNT pulses and the display stays at 6 until the next CAPTURE pulse updates it to 9.

Check the counter on Dabao’s BIO, then stop the BIO. **Move the same eight LEDs first to the FPGA and then to the discrete IC circuit suggested by bio2spec.** Use Dabao’s main CPU to send the same signals to each circuit and check that the LEDs change in the same sequence.

<a id="environment"></a>

### Set up WSL 2 on Windows

Use **Bash in WSL** to compile the program and generate circuits, **Windows PowerShell** to program Dabao, **Tera Term** to control it and the **OSS CAD Suite Command Prompt** to program the FPGA. Keep all Linux work in the same WSL distribution.

**Standard Ubuntu on WSL is sufficient through the discrete IC test in step 4.** Run `wsl --install -d Ubuntu` in an administrator PowerShell window and restart if prompted. Launch Ubuntu, create your Linux username and password, and go to step 1. If Ubuntu is already installed, run `wsl -d Ubuntu`.

**For the TR-1um schematic in step 5, we recommend the [ISHI-kai](https://ishi-kai.org/) WSL image, which includes Xschem.**

Follow [ISHI-kai’s installation instructions](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image). Be sure to select the **OpenSUSI-TR10 (Tokai Rika)** WSL image.

<a id="get-files"></a>

## 1. Compile main.c with bio-sim

Install the prerequisites in **WSL Bash**.

```bash
sudo apt update
sudo apt install -y git curl build-essential python3-venv binutils-riscv64-linux-gnu
```

If this distribution has no Rust toolchain, install Rust with the default options.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

Get the submission branch and install `bio2rtl` so you can run it from any directory.

```bash
cd ~
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd ~/bio2rtl
cargo install --locked --path . --bin bio2rtl
bio2rtl --version
```

Get the official bio-sim sources and the version of Zig used for the C build.

```bash
cd ~
git clone https://github.com/baochip/bio-sim.git
cd ~/bio-sim
git checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
python3 -m venv .venv
.venv/bin/python -m pip install ziglang==0.16.0
```

Copy the counter's `main.c` into `sw/counter/` in bio-sim and build the module.

```bash
cd ~/bio-sim/sw
mkdir counter
cp ~/bio2rtl/examples/counter_capture_8bit/bio_sim/main.c counter/
../.venv/bin/python -m ziglang build -Dmodule=counter
ls counter/counter.{rs,bin,dis}
```

| Output | Purpose |
|---|---|
| `counter.rs` | Assembly macro for embedding the program in Xous. This demo leaves it unused. |
| `counter.bin` | Machine code to load into the BIO on Dabao |
| `counter.dis` | The same machine code with its disassembly, used by bio2rtl in steps 3–5 |

Keep using the files you just built in `~/bio-sim/sw/counter/`. Create a fresh `C:\bio-demo` workspace for Windows and copy the binary and the main CPU's test commands into it.

```bash
mkdir -p /mnt/c/bio-demo
cp ~/bio-sim/sw/counter/counter.bin /mnt/c/bio-demo/
cp -R ~/bio2rtl/examples/dabao-console/replacement/apps-dabao /mnt/c/bio-demo/
```

<a id="dabao"></a>

## 2. Run the counter on Dabao

The `dabao-console` application runs on Dabao's main CPU. It sends test signals to the BIO through jumper wires. First install the firmware for the main CPU, then load the counter into the BIO.

> **Use a development board.** The first boot of developer-signed firmware erases factory secrets. Reinstalling the original firmware cannot restore them.

<a id="xous-console"></a>

### Add test commands to Xous and flash Dabao

On Windows install [Git](https://git-scm.com/downloads/win), [stable Rust](https://rustup.rs/) with the MSVC C++ build tools, and [Python 3.11 or later](https://www.python.org/downloads/windows/). Install pipx in **PowerShell**.

```powershell
py -m pip install --user pipx
py -m pipx ensurepath
```

Reopen PowerShell. Fetch the Xous fork and the upstream tags used for signing.

```powershell
cd C:\bio-demo
git clone --branch fix/dabao-bio-upload --single-branch https://github.com/doraneko94/xous-core.git
cd xous-core
git fetch --tags https://github.com/betrusted-io/xous-core.git dev
git checkout --detach 13140b2150d0ebbfe246316aa3c80c115b2e9425
```

In **File Explorer**, copy the folder `C:\bio-demo\apps-dabao` into `C:\bio-demo\xous-core`. Merge it with the existing `apps-dabao` folder and overwrite `test.rs` when prompted. The `counter.rs` and `serialpdm.rs` in this folder drive the test signals on the main CPU. Leave the `counter.rs` generated in step 1 in WSL.

<a id="xous-build"></a>

In the same PowerShell window, build from `C:\bio-demo\xous-core`. Follow any prompts to install the Xous tools.

```powershell
cargo xtask dabao dabao-console
```

<a id="xous-flash"></a>

1. Remove external wiring from Dabao. Hold **PROG** while connecting Dabao to the PC over USB.
2. From `C:\bio-demo\xous-core\target\riscv32imac-unknown-xous-elf\release`, drag **`loader.uf2`, `xous.uf2` and `apps.uf2`** together onto the **BAOCHIP** drive.
3. When copying finishes, safely eject the drive and press **PROG** with USB still connected.

<a id="bio-loader"></a>

### Load the counter into the BIO

Install bio-loader in **PowerShell**. If you already installed it with pipx, add `--force` immediately after `install`.

```powershell
cd C:\bio-demo
pipx install "git+https://github.com/doraneko94/bio-loader.git@65b53254c126c10c66263656139eb51b200167ed"
```

<a id="bio-upload"></a>

Look up Dabao under **Ports (COM & LPT)** in Device Manager. Replace `COM7` throughout this guide with that port. Keep the external wiring disconnected. If Tera Term or another application has the port open, disconnect it before uploading the `counter.bin` you built in step 1.

```powershell
bio-loader --port COM7 --code .\counter.bin --quantum 50KHz --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11
```

<a id="demo-1-counter-with-capture-register"></a>

### Wire the inputs and check the display

When you see `Reload complete`, unplug USB. Connect these three pairs of pins on Dabao with jumpers. Keep SD, QSPI and I²C peripherals that share these pins idle during the demo.

| Signal | Main CPU output | BIO input |
|---|---|---|
| COUNT (increment) | PB5 | PB1 |
| CAPTURE (update the display) | PC12 | PB2 |
| RESET (clear count and display) | PB11 | PB3 |

Use eight low-current LEDs. Connect each output through **its own 2.2 kΩ resistor** to the LED anode and connect the cathode to GND. D0 is the least significant bit.

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 |
|---|---|---|---|---|---|---|---|---|
| BIO output | PC11 | PC10 | PC8 | PC7 | PC3 | PC2 | PC1 | PC0 |

<a id="counter-test"></a>

### Control the counter in Tera Term

1. Install [Tera Term](https://github.com/TeraTermProject/teraterm/releases) on Windows. Reconnect USB, wait for Dabao to boot and open Tera Term.
2. In **New connection**, choose **Serial** and select Dabao's port (for example, `COM7`).
3. Under **Setup → Serial port**, match bio-loader's settings of `1000000` bps, 8 data bits, no parity, 1 stop bit and no flow control. Under **Setup → Terminal**, set the receive newline to `AUTO` and the transmit newline to `LF`.

After the power cycle, type the following command in **Tera Term** and press Enter to reload the saved BIO program.

```text
bio reload
```

<a id="counter-commands"></a>

Wait for **`BIO load successful`**. Enter one command at a time in Tera Term. The first `reset` reserves the main CPU's test pins.

| Command | Count | Display (hex) | LEDs on |
|---|---:|---|---|
| `test counter reset` | 0 | `00` | None |
| `test counter count 6` | 6 | `00` | None |
| `test counter capture` | 6 | `06` | D1, D2 |
| `test counter count 3` | 9 | `06` | D1, D2 |
| `test counter capture` | 9 | `09` | D0, D3 |
| `test counter reset` | 0 | `00` | None |
| `test close` | — | Release pins | — |

<a id="recovery"></a>

**Prepare to switch to the FPGA.** `test close` releases the test pins on the main CPU. Wait for `Released`, then enter this command in the same Tera Term session.

```text
bio clear
```

Wait for **`CLEAR`**. This stops the BIO and prevents the saved counter program from starting on the next power-up. If either command reports an error, retry that command and check its reply. Disconnect Tera Term and unplug Dabao.

<a id="demo-fpga"></a>

## 3. Generate SystemVerilog and test it on an FPGA

The ULX3S (ECP5-85K, v3.0.8 or v3.1.8) takes over counting, capturing the value and driving the eight LEDs. Dabao’s main CPU supplies the COUNT, CAPTURE and RESET signals.

### Generate the counter in SystemVerilog on WSL

Open **WSL Bash** in the distribution where you installed `bio2rtl` in step 1.

```bash
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
cd ~/bio-sim/sw/counter
cp ~/bio2rtl/examples/counter_capture_8bit/project.toml .
cp ~/bio2rtl/examples/counter_capture_8bit/fpga/pins.lpf .
bio2rtl deploy counter.dis -c project.toml --firmware counter.bin
```

`deploy` writes the counter circuit to `build/counter/deploy/core.sv`. The `--firmware counter.bin` option checks that the machine code in `counter.dis` matches the file you uploaded to Dabao before generating the circuit.

### Check the clock and pin assignments

The two files you copied match the wiring in this demo.

| File | What it sets |
|---|---|
| [project.toml](examples/counter_capture_8bit/project.toml) | Sampling interval and the signal names corresponding to BIO GPIO numbers |
| [pins.lpf](examples/counter_capture_8bit/fpga/pins.lpf) | Physical FPGA pin and I/O standard (`LVCMOS33`) for each signal |

The counter’s `project.toml` contains these settings.

```toml
mode = "sample-equivalent"
clock_hz = 25000000
divider = 500

[inputs]
COUNT = 1
CAPTURE = 2
RESET = 3

[outputs]
led = [16, 17, 18, 19, 23, 24, 26, 27]
```

`COUNT = 1` gives the input corresponding to BIO GPIO1 the name `COUNT`. The `led` array lists GPIOs in order from the least significant bit. GPIO16 drives `led[0]` (D0) and GPIO27 drives `led[7]` (D7).

`deploy` puts the entire FPGA circuit in one SystemVerilog file, `core.sv`. Its top module, `counter`, includes startup initialization, two-stage input synchronizers, a clock divider, the counter and the display register. The divider counts 500 cycles of the 25 MHz `clk` input between samples, so the circuit reads its inputs every 20 µs.

For example, `LOCATE COMP "led[0]" SITE "C10";` in `pins.lpf` assigns the least significant bit to FPGA ball **C10**. The board routes C10 to **J1-11 (GN3)**, where you will connect the resistor for D0.

To change only the physical pins, edit the `SITE` values in `~/bio-sim/sw/counter/pins.lpf`, then repeat synthesis, placement and routing. You can reuse `core.sv`.

### Download and extract OSS CAD Suite for Linux

Run these commands once in **WSL Bash**. They save the Linux x64 archive in your home directory and extract it to `~/oss-cad-suite`.

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

### Synthesize, place and route for the ULX3S

**In the same WSL Bash session, run the entire block, including the opening `(` and closing `)`.** Synthesize only `core.sv`. In Yosys, `-top counter` selects the top module. For placement and routing, nextpnr uses the pin assignments in `pins.lpf`. The closing `)` restores the previous search path.

```bash
(
  set -e
  export PATH="$HOME/oss-cad-suite/bin:$PATH"
  command -v yosys nextpnr-ecp5 ecppack

  cd ~/bio-sim/sw/counter
  mkdir -p build/counter/ulx3s
  cp build/counter/deploy/core.sv pins.lpf build/counter/ulx3s/
  cd build/counter/ulx3s
  yosys -p 'read_verilog -sv core.sv; synth_ecp5 -top counter -json synth.json'
  nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 \
    --json synth.json --lpf pins.lpf --textcfg counter.config --report route.json --write routed.json
  ecppack --compress counter.config counter.bit
  cp counter.bit /mnt/c/bio-demo/
)
```

The last `cp` copies **`counter.bit`** to `C:\bio-demo` on Windows. Use this file to program the ULX3S.

### Set up the programming tools on Windows

Run these commands once in **Windows PowerShell** to download OSS CAD Suite for Windows x64 to `C:\bio-demo` and extract it to `C:\Tools`.

```powershell
cd C:\bio-demo
curl.exe -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-windows-x64-20261214.tgz
New-Item -ItemType Directory -Path C:\Tools -Force
tar.exe -xzf .\oss-cad-suite-windows-x64-20261214.tgz -C C:\Tools
```

### Move the eight LEDs from Dabao to the ULX3S

**Power off both boards.** Remove the PB5–PB1, PC12–PB2 and PB11–PB3 jumpers from Dabao. Keep the eight LEDs and their individual 2.2 kΩ resistors in place. Move the eight wires from the Dabao outputs to J1 on the ULX3S as shown below.

The table uses PCB pad numbers. The square pad marks J1 pin 1. Vertical male headers swap odd and even numbers within each pair, so check the **GN/GP signal names** as well. Use the 3.3 V setting for Bank 0 (RV3 closed, RV2 open).

| LED | Disconnect from Dabao | Connect to ULX3S | `SITE` in `pins.lpf` |
|---|---|---|---|
| D0 | PC0 | J1-11 GN3 | C10 |
| D1 | PC1 | J1-12 GP3 | B9 |
| D2 | PC2 | J1-13 GN4 | A8 |
| D3 | PC3 | J1-14 GP4 | A7 |
| D4 | PC7 | J1-15 GN5 | B8 |
| D5 | PC8 | J1-16 GP5 | C8 |
| D6 | PC10 | J1-17 GN6 | C7 |
| D7 | PC11 | J1-18 GP6 | C6 |

Connect the LED cathodes, ULX3S J1-4 (GND) and Dabao GND together. Keep positive supply rails separate. Never connect two outputs. Leave the three test signals disconnected until both boards have power.

### Program the ULX3S from Windows

Connect the FTDI USB port of the ULX3S to your PC. Run this line in **PowerShell** to start the OSS CAD Suite Command Prompt.

```powershell
C:\Tools\oss-cad-suite\start.bat
```

In the **Command Prompt** that opens, detect the FPGA.

```bat
openFPGALoader -b ulx3s --detect
```

Once you see the ECP5-85K, use the same Command Prompt to load `counter.bit` into SRAM.

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\counter.bit
```

After programming finishes, type `exit` to return to PowerShell. **Keep the ULX3S connected to USB. Powering it off erases the SRAM configuration.**

### Send test signals from Dabao to the FPGA

Boot Dabao over USB. With both boards powered, connect the main CPU outputs directly to J1 on the ULX3S.

| Signal | Dabao CPU output | ULX3S input | `SITE` in `pins.lpf` |
|---|---|---|---|
| COUNT | PB5 | J1-6 GP0 | B11 |
| CAPTURE | PC12 | J1-8 GP1 | A10 |
| RESET | PB11 | J1-7 GN1 | A11 |

<a id="compare"></a>

**Leave the BIO stopped.** Skip both the upload and `bio reload`. Reconnect Tera Term to Dabao’s COM port and enter these commands one at a time.

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

The external LEDs should show **`00 → 00 → 06 → 06 → 09 → 00`**, just as in step 2. D1 and D2 should stay lit after `count 3`. The next `capture` should switch the display to D0 and D3.

The BIO and the FPGA both sample at 50 kHz. The sampling instants can differ, so compare the settled display after each command.

After `Released`, disconnect Tera Term. Remove the three test signal wires while both boards still have power. Turn off both boards and disconnect the eight display wires and common ground from the ULX3S.

<a id="demo-ic"></a>
<a id="reports"></a>

## 4. Select ICs with bio2spec and test the circuit on a breadboard

Run the analysis in **WSL Bash** and open the output directory in File Explorer.

```bash
cd ~/bio-sim/sw/counter
bio2rtl spec counter.dis
(cd build/counter/spec && explorer.exe .)
```

Open `report.html` in a browser and select the three-chip configuration under **Discrete IC solutions**. In the **Physical wiring diagram**, `GPIO1`, `GPIO2` and `GPIO3` correspond to **COUNT, CAPTURE and RESET**, respectively. The IC circuit generates `clear_n` by inverting RESET.

**Leave the BIO stopped and move the eight LEDs and their resistors from the ULX3S to the breadboard.** Dabao continues to supply only the test signals.

### Wire power to the three ICs

With power off, insert these DIP parts into the breadboard. Wire the 3.3 V and ground rails as shown. Share GND with Dabao. Place **one 100 nF ceramic capacitor between each IC's supply and ground pins**, close to the package.

| Part | Function | 3.3 V | GND |
|---|---|---:|---:|
| U1 SN74HC393N | F1. Increments on each falling edge of COUNT | 14 | 7 |
| U2 SN74HC273N | F2. Captures the count on the rising edge of CAPTURE and holds it for display | 20 | 10 |
| U3 SN74HC04N | Inverts RESET | 14 | 7 |

<a id="ic-control"></a>

### Prepare the COUNT, CAPTURE and RESET connections

Wire the IC inputs first. **Connect the CPU outputs only after both Dabao and the breadboard have power.** The report’s `SN74HC393N#1.1` means pin 1 of U1, written as `U1.1` below.

| Report | Signal | Dabao CPU output | IC inputs | Connect a 10 kΩ resistor to |
|---|---|---|---|---|
| GPIO1 | COUNT | PB5 | U1.1 | 3.3 V |
| GPIO2 | CAPTURE | PC12 | U2.11 | GND |
| GPIO3 | RESET | PB11 | U1.2, U1.12, U3.1 | GND |

Connect a separate 10 kΩ resistor from each signal to the rail in the last column. For RESET, join pins 2 and 12 of U1 and pin 1 of U3, then connect a single resistor from that junction to GND.

### Invert RESET with U3 and send it to U2

**Connect pin 2 of U3 (output) directly to pin 1 of U2 (input).** This wire carries `clear_n`. Keep it separate from Dabao.

U1 resets on High and U2 on Low. Running `test counter reset` drives RESET High and sets the count in U1 to 0. U3 inverts RESET, driving `clear_n` Low so U2 also displays 0. During normal operation, RESET is Low and `clear_n` is High.

Tie unused U3 inputs (3, 5, 9, 11, 13) to GND. Leave unused outputs (4, 6, 8, 10, 12) open.

### Connect the counter to the display register

The report labels the eight wires carrying the count from U1 to U2 as `count0` through `count7`. Connect the U1 output to the U2 input in each row. **For `count3`, connect pin 6 of U1 to both pin 8 of U2 and pin 13 of U1.** This clocks the upper four bits from the lower counter.

| U1 to U2 | U1 output | U2 input | U2 output | Output label in report | LED |
|---|---:|---:|---:|---|---|
| count0 | 3 | 3 | 2 | GPIO16 | D0 |
| count1 | 4 | 4 | 5 | GPIO17 | D1 |
| count2 | 5 | 7 | 6 | GPIO18 | D2 |
| count3 | 6 | 8 | 9 | GPIO19 | D3 |
| count4 | 11 | 13 | 12 | GPIO23 | D4 |
| count5 | 10 | 14 | 15 | GPIO24 | D5 |
| count6 | 9 | 17 | 16 | GPIO26 | D6 |
| count7 | 8 | 18 | 19 | GPIO27 | D7 |

Move the D0–D7 leads from J1-11 through J1-18 to the **U2 output** pins listed above. Keep each 2.2 kΩ resistor in series with its LED and connect the cathodes to common GND. Labels such as `GPIO16` identify the original BIO outputs. Leave those pins on Dabao disconnected.

### Check the LEDs on the breadboard

Supply 3.3 V to the ICs and power Dabao over USB. Connect **PB5 to COUNT, PC12 to CAPTURE and PB11 to RESET**. Reconnect to Dabao’s COM port in Tera Term and enter one command at a time.

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

Check for **`00 → 00 → 06 → 06 → 09 → 00`**, the same sequence as in steps 2 and 3. Once you see `Released`, disconnect Tera Term, remove the three signal leads and turn off both supplies.

<a id="demo-asic"></a>

## 5. Optional — Generate a TR-1um schematic and open it in Xschem

Open **Bash** with the same WSL distribution and user as in step 3. Reuse `counter.dis` and `project.toml`. The TR-1um circuit has a `chip_reset` input for initialization, separate from the counter’s `RESET` input. The FPGA pin assignments in `pins.lpf` do not apply here.

Use Yosys from the OSS CAD Suite installation in step 3 for standard-cell mapping and equivalence checking.

```bash
cd ~/bio-sim/sw/counter
"$HOME/oss-cad-suite/bin/yosys" -V &&
BIO2RTL_PROOF_YOSYS="$HOME/oss-cad-suite/bin/yosys" \
  bio2rtl build counter.dis -c project.toml --build-dir build/counter/tr1um
```

When the `READY:` line shows the path to `counter_core.sch`, the schematic is ready.

The TR-1um cell libraries for Xschem should be under `$PDK_ROOT/libs.tech/xschem` or `$PDK_ROOT/$PDK/libs.tech/xschem`. Run the following three lines **only if you need to install the PDK**.

```bash
git clone https://github.com/OpenSUSI/TR-1um.git ~/bio-demo-pdk
git -C ~/bio-demo-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$HOME/bio-demo-pdk"
```

Open the generated `counter_core.sch` and inspect the cells that implement the counter and display register.

```bash
cd ~/bio-sim/sw/counter/build/counter/tr1um/xschem
bash ~/bio2rtl/examples/prepare_demo_xschem.sh .
xschem --rcfile xschemrc.bio2rtl counter_core.sch
```

<a id="demo-2-serial-input-pulse-density-modulator"></a>
<a id="pdm-test"></a>
<a id="pdm-commands"></a>

## Serial-input 8-bit PDM demo

This demo dims an LED by varying the density of output pulses. Move the same external LED and its 2.2 kΩ resistor from **PC0 on Dabao to J1-11 (GN3, C10) on the ULX3S, then to pin 2 of the HC175**. The files are in [examples/serial_pdm_8bit/](examples/serial_pdm_8bit/).

| Purpose | Files |
|---|---|
| C source for bio-sim | `bio_sim/main.c` |
| Wiring and commands for all three stages | [README_en.md](examples/serial_pdm_8bit/README_en.md) |
| Shared FPGA and TR-1um settings, and ULX3S pin assignments | `project.toml`, `fpga/pins.lpf` |
| IC wiring and test vectors | `wiring.md`, `vectors.json` |

<a id="rebuild"></a>
<a id="demo-bio2spec"></a>
<a id="portable-rtl"></a>
<a id="project-settings"></a>

## Use your own BIO program

In **WSL Bash**, put your C program in a file such as `~/bio-sim/sw/my_bio/main.c`. If you already have a `.dis` listing with linked instruction bytes, start in its directory with the `bio2rtl` command you need.

```bash
cd ~/bio-sim/sw
../.venv/bin/python -m ziglang build -Dmodule=my_bio
cd my_bio
bio2rtl spec my_bio.dis
bio2rtl deploy my_bio.dis
```

- `spec` writes HTML, JSON and SVG to `build/my_bio/spec/`.
- With no configuration, `deploy` writes a generic core to `build/my_bio/deploy/core.sv`. Supply `sample_enable` externally to select when the core reads its inputs. Add `--firmware my_bio.bin` to check the machine code. Keep the matching `.bin` beside a listing that omits data.
- If an earlier result occupies the output directory, add `-o NEW_DIRECTORY` to `spec` or `deploy`.

**To generate an FPGA top module**, adapt the clock and divider in the `project.toml` from step 3. List each GPIO once in `[inputs]` or `[outputs]`, with the least significant bit first in arrays. For bidirectional pins or pins with a changing output enable, use the generic core to access data and output enable separately.

Check the settings and generate the top module `my_bio` in `build/my_bio/fpga/core.sv`. For the ULX3S, prepare a `pins.lpf` with matching signal names and follow the synthesis and routing steps in step 3.

```bash
bio2rtl check my_bio.dis -c project.toml
bio2rtl deploy my_bio.dis -c project.toml -o build/my_bio/fpga
```

To generate a TR-1um schematic, reuse the same settings.

```bash
BIO2RTL_PROOF_YOSYS="$HOME/oss-cad-suite/bin/yosys" \
  bio2rtl build my_bio.dis -c project.toml --build-dir build/my_bio/tr1um
```

Pass `project.toml` explicitly with `-c`. Without it, the CLI looks for `bio2rtl.toml`.

Both demos set the divider to 500 in `project.toml` and compare outputs for the same input samples (`sample-equivalent`). Timing verification for the supplied assembly listings uses each demo’s separate `timing.toml` with a divider of 1,250 for the counter and 512 for PDM.

<a id="results"></a>

## Current support and next steps

| Tool | Supported today | Limits and further work |
|---|---|---|
| bio2rtl | Generates SystemVerilog and TR-1um circuits for supported GPIO sampling loops, including counters, PDM, PWM and shift registers. | Some programs depend on FIFO waits or external memory that the converter cannot model. Further work includes supporting more instruction patterns and I/O behavior. |
| bio2spec | Identifies functions, pins and internal state. Suggests ICs and their wiring, or candidate MCUs with estimated processing rates. | A whole-circuit replacement may be unavailable. Further work includes expanding the parts catalog and checking speed estimates against measurements. |

We verified both demos on Dabao’s BIO, the ULX3S and the discrete IC circuits. The counter holds its display until the next CAPTURE pulse. The serial PDM changes LED brightness as the input value changes.

The hardware observations apply to the C images built in the walkthroughs. Reports for the bundled assembly listings identify their separate digital comparisons. [Verification records](docs/VERIFICATION.md#baochip-hackathon-2026)

All six published C examples passed ECP5 synthesis and TR-1um mapping.
