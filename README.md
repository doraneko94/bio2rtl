# bio2rtl — Baochip Hackathon 2026

[日本語](README_ja.md)

**bio2rtl turns a program you run on Baochip’s BIO into SystemVerilog for an FPGA or a TR-1um standard-cell circuit.** The BIO is a programmable I/O engine that runs independently of the main CPU. **bio2spec** (`bio2rtl spec`) analyzes the same machine code to identify functions and pins, then suggests combinations of commercial ICs and possible microcontrollers.

## Demo — An 8-bit counter with a captured LED display

Display an eight-bit count on eight LEDs. Count six pulses and send CAPTURE to display six. Count three more and the LEDs still show six. The next CAPTURE updates the display to nine.

Start with the BIO on Dabao. Then stop the BIO, **move the same eight LEDs to the FPGA** and repeat the test. Finally, build the circuit suggested by bio2spec on a breadboard and compare its display with the BIO.

> Hardware testing is still pending. The LED patterns below are expected results.

<a id="environment"></a>

### Set up WSL 2 on Windows

Use **Bash in WSL** to compile the program and generate circuits, **Windows PowerShell** to program Dabao, **Tera Term** to control it and the **OSS CAD Suite Command Prompt** to program the FPGA. Keep all Linux work in the same WSL distribution.

**Standard Ubuntu is sufficient through step 4.** Run `wsl --install -d Ubuntu` in an administrator PowerShell window and restart if prompted. Launch Ubuntu, create your Linux username and password, and go to step 1. If Ubuntu is already installed, run `wsl -d Ubuntu`.

**For the TR-1um schematic in step 5, start with the ISHI-kai WSL image, which includes Xschem.**

1. If you need to install WSL, run `wsl --install --no-distribution` in an administrator PowerShell window and restart if prompted.
2. Download the **OpenSUSI-TR10 (Tokai Rika)** WSL image from [ISHI-kai](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image). Extract it to a permanent location.
3. In the directory containing `ext4.vhdx`, open a regular PowerShell window and run both lines below. Keep the disk file in place. Use only the second line for subsequent launches.

```powershell
wsl --import-in-place ISHI-TR10 .\ext4.vhdx
wsl -d ISHI-TR10 -u ishi-kai
```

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

Open **WSL Bash** in the distribution where you installed `bio2rtl` in step 1. If the prompt shows `(OSS CAD Suite)`, open a fresh tab for the same distribution.

```bash
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
cd ~/bio-sim/sw/counter
bio2rtl deploy counter.dis --firmware counter.bin
```

`--firmware counter.bin` checks that the machine code in `counter.dis` matches the file you uploaded to Dabao. The command writes `build/counter/deploy/core.sv`. This counter build needs no `project.toml`.

### Identify the ULX3S clock and pin assignments

Combine the generated `core.sv` with two files from `~/bio2rtl/examples/counter_capture_8bit/fpga/`. **You can use these files unchanged for the wiring below.**

| File | Role |
|---|---|
| `core.sv` (just generated) | Counts falling edges on COUNT and captures the display value on rising edges of CAPTURE. |
| [top.sv](examples/counter_capture_8bit/fpga/top.sv) | Passes the three inputs through a two-stage synchronizer and samples them every 1,250 cycles of the 25 MHz clock. Maps the captured bits to `led[0]` through `led[7]`. |
| [pins.lpf](examples/counter_capture_8bit/fpga/pins.lpf) | Assigns physical FPGA pins and the `LVCMOS33` I/O standard to the clock, three inputs and eight LED outputs. |

For example, `LOCATE COMP "led[0]" SITE "C10";` in `pins.lpf` assigns the least significant bit to FPGA ball **C10**. The board routes C10 to **J1-11 (GN3)**, where you will connect the resistor for D0.

For a different pin layout, edit the `SITE` values in the original `pins.lpf` above, then repeat synthesis, placement and routing. Reuse the generated `core.sv`.

### Download and extract OSS CAD Suite for Linux

Run these commands once in **WSL Bash**. They save the Linux x64 archive in your home directory and extract it to `~/oss-cad-suite`.

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

### Synthesize, place and route for the ULX3S

**In the same WSL Bash session, run the entire block, including the opening `(` and closing `)`.** Yosys synthesizes both `.sv` files. The `--lpf pins.lpf` option tells nextpnr which pin assignments to use during placement and routing. The closing `)` restores the original search path.

```bash
(
  set -e
  export PATH="$HOME/oss-cad-suite/bin:$PATH"
  command -v yosys nextpnr-ecp5 ecppack

  cd ~/bio-sim/sw/counter
  mkdir -p build/counter/ulx3s
  cp build/counter/deploy/core.sv build/counter/ulx3s/
  cp ~/bio2rtl/examples/counter_capture_8bit/fpga/{top.sv,pins.lpf} build/counter/ulx3s/
  cd build/counter/ulx3s
  yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json'
  nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 \
    --json synth.json --lpf pins.lpf --textcfg top.config --report route.json --write routed.json
  ecppack --compress top.config top.bit
  cp top.bit /mnt/c/bio-demo/counter.bit
)
```

`ecppack` creates `top.bit`. The final `cp` copies it to **`C:\bio-demo\counter.bit`** on Windows. Use that file to program the ULX3S.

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

The BIO samples every 20 µs (50 kHz) and the FPGA every 50 µs (20 kHz). This test compares the settled display after each command. The exact switching times may differ.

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

### Restore the BIO counter

The `bio clear` command in step 2 disabled automatic startup. Upload `counter.bin` again to compare the BIO with the ICs. You can keep the existing UF2 firmware. Leave the ULX3S disconnected, power only Dabao over USB, close Tera Term and run these commands in **PowerShell**.

```powershell
cd C:\bio-demo
bio-loader --port COM7 --code .\counter.bin --quantum 50KHz --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11
```

After `Reload complete`, unplug Dabao. Connect the resistor leads for D0 through D7 to **PC0, PC1, PC2, PC3, PC7, PC8, PC10 and PC11**, in that order.

### Wire power to the three ICs

With power off, insert these DIP parts into the breadboard. Supply 3.3 V and share GND with Dabao. Place **one 100 nF ceramic capacitor between each IC's supply and ground pins**, close to the package.

| Part | Function | 3.3 V | GND |
|---|---|---:|---:|
| U1 SN74HC393N | F1. Increments on each falling edge of COUNT | 14 | 7 |
| U2 SN74HC273N | F2. Captures the count on the rising edge of CAPTURE and holds it for display | 20 | 10 |
| U3 SN74HC04N | Inverts RESET | 14 | 7 |

<a id="ic-control"></a>

### Send the same three signals to the BIO and the ICs

Restore the three jumpers from step 2 and branch each signal to the ICs. **Connect the CPU output, BIO input and all IC inputs in each row together.** For example, `SN74HC393N#1.1` in the report means pin 1 of U1, shown as `U1.1` below.

| Report | Signal | CPU output | BIO input | IC inputs | Other end of 10 kΩ resistor |
|---|---|---|---|---|---|
| GPIO1 | COUNT | PB5 | PB1 | U1.1 | 3.3 V |
| GPIO2 | CAPTURE | PC12 | PB2 | U2.11 | GND |
| GPIO3 | RESET | PB11 | PB3 | U1.2, U1.12, U3.1 | GND |

Connect one 10 kΩ resistor from each signal to the rail in the last column. For RESET, join PB11, PB3, pins 2 and 12 of U1 and pin 1 of U3. Connect one resistor from that common line to GND.

### Wire the inverted reset between the ICs

**For `clear_n`, run one wire from pin 2 of U3 to pin 1 of U2.** Keep this wire separate from Dabao.

U1 clears on High and U2 clears on Low. Running `test counter reset` drives RESET High, clearing the count in U1. U3 inverts RESET, driving `clear_n` Low so U2 clears the display. During normal operation, RESET is Low and `clear_n` is High.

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

Use **a separate set of eight low-current LEDs** for U2. Connect each output through its own 2.2 kΩ resistor to the LED anode. Connect the cathodes to GND. The GPIO labels on U2 outputs, such as `GPIO16`, identify the corresponding BIO outputs for comparison. **Never connect a U2 output directly to a Dabao output.**

### Compare the BIO and the breadboard

Power the 3.3 V circuit and Dabao. Reconnect to Dabao's COM port in **Tera Term**, enter `bio reload` and wait for `BIO load successful`. The first RESET initializes both circuits. Pause after each command to compare the displays.

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

Both displays should show **`00 → 00 → 06 → 06 → 09 → 00`**. After `Released`, disconnect in Tera Term and turn off the power.

<a id="demo-asic"></a>

## 5. Optional — Generate a TR-1um schematic and open it in Xschem

Open **WSL Bash** in the distribution where you installed `bio2rtl` in step 1. Generate a standard-cell circuit from `counter.dis`. Divide 25 MHz by 500 for a 50 kHz sample rate, matching the setting on Dabao. The `sample-equivalent` mode compares behavior for the same sequence of input samples.

**Use Ubuntu 24.04’s Yosys 0.33 for TR-1um.** The OSS CAD Suite version from step 3 triggers `unmapped cell $scopeinfo` in this build. Install the Ubuntu package once.

```bash
sudo apt update
sudo apt install -y yosys
```

Check the version and generate the schematic using `/usr/bin/yosys`.

```bash
cd ~/bio-sim/sw/counter
cat > sample.toml <<'EOF'
mode = "sample-equivalent"
clock_hz = 25000000
divider = 500
EOF

/usr/bin/yosys -V &&
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  bio2rtl build counter.dis -c sample.toml --build-dir build/counter/tr1um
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

This example dims an LED by varying the density of output pulses. The ULX3S version uses one onboard LED. Its files are in [examples/serial_pdm_8bit/](examples/serial_pdm_8bit/).

| Purpose | Files |
|---|---|
| C source for bio-sim | `bio_sim/main.c` |
| Dabao wiring and commands | `README.md` |
| ULX3S wrapper and pins for the timing-equivalent core | `fpga/top.sv`, `fpga/pins.lpf` |
| IC wiring and test vectors | `wiring.md`, `vectors.json` |
| Timing configuration for the supplied `serial_pdm.dis` | `project.toml` |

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
- `deploy` generates `build/my_bio/deploy/core.sv`. Add `--firmware my_bio.bin` to compare the binary against the listing. Keep the matching `.bin` beside a listing that omits linked data.
- If an earlier result occupies the output directory, add `-o NEW_DIRECTORY` to `spec` or `deploy`.

**To use your design on the ULX3S**, follow the approach in step 3. Map BIO GPIO numbers to input and output signals in `top.sv`, then assign those signals to physical FPGA pins in `pins.lpf`. The TOML `[pins]` section gives names to BIO GPIOs.

**To build a TR-1um circuit**, install Yosys as in step 5 and set the clock and divider in `project.toml`. Run these commands to check the settings and generate the circuit.

```bash
bio2rtl check my_bio.dis -c project.toml
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  bio2rtl build my_bio.dis -c project.toml --build-dir build/my_bio/tr1um
```

Without `-c`, the CLI searches for a file named `bio2rtl.toml`.

<a id="results"></a>

## Current support and next steps

| Tool | Supported today | Limits and further work |
|---|---|---|
| bio2rtl | Generates SystemVerilog and TR-1um circuits for supported GPIO sampling loops, including counters, PDM, PWM and shift registers. | Some programs depend on FIFO waits or external memory that the converter cannot model. Further work includes supporting more instruction patterns and I/O behavior. |
| bio2spec | Identifies functions, pins and internal state. Suggests ICs and their wiring, or candidate MCUs with estimated processing rates. | A whole-circuit replacement may be unavailable. Further work includes expanding the parts catalog and checking speed estimates against measurements. |

All six published C demos passed ECP5 synthesis and TR-1um mapping. Circuit generation alone cannot establish power-up behavior or physical timing. The next hardware checks are pin waveforms and delays on Dabao, the FPGA and the ICs.
