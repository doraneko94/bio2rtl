# Serial-input 8-bit pulse-density modulator

[日本語](README.md)

Complete the [shared setup and Dabao firmware installation](../../README.md#environment) once. Both demos use the same firmware.

Dabao’s main CPU sends an 8-bit level and a TICK signal to control LED brightness. Move the same external LED and its 2.2 kΩ resistor from the BIO to the ULX3S and then to the discrete IC circuit.

<a id="pdm-test"></a>

## 1. Dim the LED with the BIO on Dabao

If the counter test is running, enter `test close`, wait for `Released` and disconnect Tera Term. Disconnect the test signals from any external circuit, switch off power and remove all counter wiring. PB11, PC10 and PC11 change roles between demos.

In **WSL Bash**, build the PDM program from [main.c](bio_sim/main.c).

```bash
cd ~/bio-sim/sw
mkdir serial_pdm
cp ~/bio2rtl/examples/serial_pdm_8bit/bio_sim/main.c serial_pdm/
../.venv/bin/python -m ziglang build -Dmodule=serial_pdm
cp serial_pdm/serial_pdm.bin /mnt/c/bio-demo/
```

Power Dabao over USB. With Tera Term disconnected, upload the program in **Windows PowerShell**. Replace `COM7` with Dabao’s port.

```powershell
cd C:\bio-demo
bio-loader --port COM7 --code .\serial_pdm.bin --quantum 50KHz --pads PB1,PB2,PB3,PB11,PB12,PC0
```

Wait for `Reload complete`, then unplug USB.

<a id="pins"></a>

### Connect the test signals and LED

With Dabao powered off, jumper each CPU output to the **BIO input** in the same row. In later steps, move those CPU connections to the ULX3S and then to the ICs. Connect only one circuit at a time.

| Signal | Dabao CPU output | Dabao BIO input | ULX3S pad / FPGA pin | IC input |
|---|---|---|---|---|
| DATA | PB5 | PB1 | J1-6 / B11 | U1.14 |
| SHIFT_CLK | PC12 | PB2 | J1-8 / A10 | U1.11 |
| LATCH | PB4 | PB3 | J1-7 / A11 | U1.12 |
| RESET_n | PC10 | PB11 | J1-10 / A9 | U4.1, U5.1 |
| TICK | PC11 | PB12 | J1-9 / B10 | U4.11, U5.9 |

The [IC wiring table](wiring.md) and report refer to PB1, PB2, PB3, PB11 and PB12 by their GPIO numbers, and to PC0 as GPIO16. PDM_OUT (GPIO16) drives the LED from **PC0** on Dabao, **J1-11 (GN3, C10)** on the ULX3S or **pin 2 of U5** on the IC circuit.

Disable SD and QSPI peripherals that share PC11. The [demo console](../dabao-console/README.md) uses this pin for TICK.

Connect PC0 through the 2.2 kΩ resistor to the anode of a low-current LED. Connect the cathode to GND.

Reconnect USB. In **Tera Term**, choose **New connection → Serial** and select Dabao’s COM port. Set `1000000` bps, 8 data bits, no parity, 1 stop bit and no flow control. Set the receive newline to `AUTO` and the transmit newline to `LF`.

<a id="pdm-commands"></a>

### Run the same dimming sequence on all three circuits

For the BIO stage only, enter `bio reload` in Tera Term and wait for `BIO load successful`. Enter the commands below one at a time, a few seconds apart. The LED should start off, brighten in steps and turn off again.

```text
test serialpdm level 0
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
```

After the last `level 0`, **wait at least one TICK** before running the next command. If TICK stops before the zero level takes effect, the output can remain high.

```text
test close
```

Wait for `Released`. This completes the sequence for the FPGA and discrete IC stages.

### Stop the BIO

After the initial BIO test, enter the following command in the same Tera Term session.

```text
bio clear
```

Wait for `CLEAR`, disconnect Tera Term and unplug USB. Remove the five jumpers between the CPU outputs and BIO inputs. From here on, leave the BIO stopped. Use the same firmware to generate test signals without uploading or reloading the BIO program.

### Optional waveform checks

On the first `test serialpdm level` command after power stabilizes, the CPU holds RESET_n low and sends eight bits, most significant bit first. It pulses LATCH, releases reset and starts TICK. The HC595 storage register has no defined power-up value. The CPU handles level changes and resets when TICK returns low and resumes a running clock on the next cycle.

The CPU targets 1 kHz by calibrating a 500 µs half-period delay. Scheduling and IOX access introduce variation. At the BIO’s 50 kHz sampling rate (20 µs per sample), each nominal 500 µs high or low phase spans 25 samples. Allow margin for setup, hold and clock tolerance. You can shift in data while TICK runs. For the DIP circuit, separate LATCH from TICK and allow the sum to settle before TICK.

For levels 0, 64, 128, 192 and 255, the output is high for 0, 64, 128, 192 and 255 intervals per 256 TICKs, respectively. At a uniform TICK period, these correspond to duty cycles of 0%, 25%, 50%, 75% and 99.61%. At LEVEL = 1 and TICK = 1 kHz, the interval between pulses is 256 ms. Check perceived brightness and period jitter on the board.

## 2. Move the LED to the ULX3S and repeat the test

Set up the Linux and Windows versions of OSS CAD Suite as described in [step 3 of the counter demo](../../README.md#demo-fpga). In **WSL Bash**, generate the circuit using the `serial_pdm.dis` file you built in step 1. The command checks its machine code against the binary uploaded to Dabao.

```bash
cd ~/bio-sim/sw/serial_pdm
cp ~/bio2rtl/examples/serial_pdm_8bit/project.toml .
cp ~/bio2rtl/examples/serial_pdm_8bit/fpga/pins.lpf .
bio2rtl deploy serial_pdm.dis -c project.toml --firmware serial_pdm.bin
```

[project.toml](project.toml) defines five inputs and sets `led = 16`. The top module `serial_pdm` in `core.sv` synchronizes the inputs in two stages. It divides the 25 MHz clock by 500 to sample at 50 kHz. [pins.lpf](fpga/pins.lpf) assigns the `led` output to C10.

Run synthesis, placement and routing in the same Bash session.

```bash
(
  set -e
  export PATH="$HOME/oss-cad-suite/bin:$PATH"
  cd ~/bio-sim/sw/serial_pdm
  mkdir -p build/serial_pdm/ulx3s
  cp build/serial_pdm/deploy/core.sv pins.lpf build/serial_pdm/ulx3s/
  cd build/serial_pdm/ulx3s
  yosys -p 'read_verilog -sv core.sv; synth_ecp5 -top serial_pdm -json synth.json'
  nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 \
    --json synth.json --lpf pins.lpf --textcfg serial_pdm.config --report route.json --write routed.json
  ecppack --compress serial_pdm.config serial_pdm.bit
  cp serial_pdm.bit /mnt/c/bio-demo/
)
```

Turn off both boards. Move the resistor lead from PC0 to **J1-11 (GN3)**. Connect the LED cathode, J1-4 and Dabao GND together. J1 numbers refer to PCB pads. The square pad marks pin 1. Vertical male headers swap the odd and even numbers within each pair. Set Bank 0 to 3.3 V (RV3 connected, RV2 open). Keep the boards’ positive supply rails separate.

Connect the FTDI USB port on the ULX3S to the PC. In **Windows PowerShell**, run `C:\Tools\oss-cad-suite\start.bat`. Use the Command Prompt that opens to program SRAM.

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\serial_pdm.bit
```

Keep the ULX3S powered and boot Dabao over USB. Once both boards have power, connect the five CPU outputs to the **ULX3S pads** listed in step 1. Reconnect Tera Term to Dabao and repeat the dimming sequence starting with `test serialpdm level 0`. Finish with the LED off, run `test close` and wait for `Released`. Remove the five signal wires before switching off both boards.

## 3. Move the LED to the five-chip circuit and repeat the test

Disconnect the ULX3S. Run the following commands in **WSL Bash**. Open `report.html` and find the five-chip configuration under **Discrete IC solutions**.

```bash
cd ~/bio-sim/sw/serial_pdm
bio2rtl spec serial_pdm.dis
(cd build/serial_pdm/spec && explorer.exe .)
```

With power off, assemble the circuit using the [DIP pin table](wiring.md). Each pair of columns gives a pin number and its signal. Connect pins with matching signal names and leave `NC` pins open.

| Part | Quantity | Function or connection |
|---|---:|---|
| U1 TC74HC595AP(F) | 1 | Receives serial data and holds the latched value. |
| U2 and U3 CD74HC283E | 2 | Connect C4 of the low four-bit adder to C0 of the high four-bit adder. |
| U4 SN74HC273N | 1 | Feeds the eight-bit sum back to the adders. |
| U5 TC74HC175AP(F) | 1 | Captures the carry from the upper adder on TICK. |
| 100 nF ceramic capacitor | 5 | Place one close to each IC between its supply and GND pins. |
| 10 kΩ resistor | 5 | Connect one each from DATA, SHIFT_CLK, LATCH, TICK and RESET_n to GND. |
| Low-current LED and 2.2 kΩ resistor | 1 each | Move the resistor lead from J1-11 to pin 2 of U5. Connect the cathode to GND. |

This build uses Toshiba TC74HC595AP(F) and TC74HC175AP(F) devices with the same pinouts as the SN74HC595N and SN74HC175N listed in the report. **Leave pin 10 of U5 open. It is an output.** [TC74HC175AP datasheet](https://toshiba.semicon-storage.com/info/docget.jsp?did=12022&prodName=TC74HC175AP)

Connect the IC circuit’s ground to Dabao GND. Supply 3.3 V to the ICs and boot Dabao. Connect the five CPU outputs to the **IC inputs** listed in step 1. In Tera Term, repeat the dimming sequence starting with `test serialpdm level 0`. Finish with the LED off, run `test close` and wait for `Released`. Disconnect the signal wires before turning off power.

## 4. Optional — Generate a TR-1um schematic

In the same WSL environment used for the counter, open Bash and select the `project.toml` used for the FPGA.

```bash
cd ~/bio-sim/sw/serial_pdm
BIO2RTL_PROOF_YOSYS="$HOME/oss-cad-suite/bin/yosys" \
  bio2rtl build serial_pdm.dis -c project.toml --build-dir build/serial_pdm/tr1um
```

Set up the PDK as described in [step 5 of the counter demo](../../README.md#demo-asic), then open the schematic.

```bash
cd ~/bio-sim/sw/serial_pdm/build/serial_pdm/tr1um/xschem
bash ~/bio2rtl/examples/prepare_demo_xschem.sh .
xschem --rcfile xschemrc.bio2rtl serial_pdm_core.sch
```

## BIO behavior and verification

The active level stays constant while new data shifts in. LATCH updates the level and preserves the accumulated error. On each rising edge of TICK, the circuit adds the latched LEVEL to the previous error, feeds back the low eight bits and holds the carry on PDM_OUT. RESET_n low clears the error and output.

If the BIO samples several rising edges together, TICK uses the previous LEVEL, LATCH uses the previous shift register value and SHIFT uses the current DATA. Separate the signal transitions in time when comparing with the discrete ICs. [BIO program](program.S) · [Alternative implementation](alternative.S) · [Independent reference and stimuli](reference.py)

For the C build, we compared the official BIO simulator, generated RTL, synthesized circuit and IC model with an independent reference over 256 levels and 256 TICKs per level. The demo uses sample equivalence with a divider of 500. [Verification records](../../docs/practical/fpga-ports.json)

For the bundled assembly build, [timing.toml](timing.toml) specifies a 25 MHz clock, a divider of 512 and snap enabled. Timing checks L1–L3 passed. L4 is UNKNOWN.

We verified on Dabao’s BIO, the ULX3S and the five-chip circuit that changing the level changes the brightness of the same external LED.

At 3.3 V, a 2.2 kΩ resistor limits the Dabao output current to at most 1.5 mA. The LED’s forward voltage reduces the actual current. [Baochip electrical specifications and I/O banks](https://github.com/baochip/baochip-1x/blob/main/docs/src/ch01-00-electrical-specifications.md)
