# Build and test the two ULX3S designs

[日本語版](FPGA_REPRODUCTION_ja.md)

This guide starts with the instruction bytes in the bundled Clock Divider and I²C GPIO Expander listings and ends with a bitstream for each design. Both designs were synthesized, placed and routed for the ULX3S 85K (Lattice ECP5 LFE5U-85F-6BG381C). The owner confirmed the divider on hardware using Dabao. The expander hardware test is **NOT_TESTED**.

## 1. Install the build tools

Use Bash on Linux or WSL. Start in the root of the `submission/hackathon-2026` checkout or the extracted source archive.

| Tool | Tested version and purpose |
|---|---|
| Rust and Cargo | Stable 1.100.1. Use the committed Cargo.lock to build the Rust compiler. [rustup](https://rustup.rs/) |
| Verilator | 5.020 with a C++ compiler, Make and Perl for RTL simulation. Verilator is available under LGPL-3.0 or Artistic-2.0. [Installation](https://verilator.org/guide/latest/install.html) |
| Yosys, nextpnr-ecp5 and ecppack | Synthesis, place-and-route and bitstream packing. The pinned YoWASP packages below include the ECP5 device data. Native executables can also be selected through the same environment variables. Yosys and nextpnr use the ISC license. [Yosys](https://github.com/YosysHQ/yosys) · [nextpnr](https://github.com/YosysHQ/nextpnr) · [Trellis data](https://github.com/YosysHQ/prjtrellis-db) |
| openFPGALoader | 1.2.0, Apache-2.0. Needed on the machine with USB access for the bench steps. The Windows MSYS2 UCRT64 package is `mingw-w64-ucrt-x86_64-openFPGALoader`. [Installation](https://trabucayre.github.io/openFPGALoader/guide/install.html) |

With Rust and Verilator installed, run this in one shell. The Python environment is for the external YoWASP tools. The bio2rtl compiler and report reader run in Rust.

```bash
cargo build --release --bin bio2rtl --locked
verilator --version
python3 -m venv "${TMPDIR:-/tmp}/bio2rtl-fpga-tools"
source "${TMPDIR:-/tmp}/bio2rtl-fpga-tools/bin/activate"
pip install 'yowasp-yosys==0.71.0.0.post1285' 'yowasp-nextpnr-ecp5==0.11.1.0.post826' 'yowasp-runtime==1.96' 'wasmtime==47.0.1'
export YOSYS=yowasp-yosys NEXTPNR_ECP5=yowasp-nextpnr-ecp5 ECPPACK=yowasp-ecppack
export BIO2RTL_PROOF_YOSYS=yowasp-yosys VERILATOR=verilator
```

## 2. Generate the circuits and reports

Choose a new output directory. The script uses the instruction bytes from each tracked disassembly and its adjacent project TOML. To check an independently assembled binary, supply `--firmware program.bin` to the individual `deploy` command. [Build script](../tools/reproduce_fpga.sh)

```bash
tools/reproduce_fpga.sh "$PWD/build/submission" ulx3s-85
```

| Path under `build/submission/` | Contents |
|---|---|
| `divider/`, `i2c/` | Executable `program.bin`, vendor-independent `core.sv`, and deployment reports |
| `<design>/ulx3s-85/` | Board wrapper `top.sv`, pin constraints `pins.lpf`, bitstream `top.bit`, stage results `stages.tsv` and timing report `route.json` |
| `<design>/tr1um/` | TR-1um structural Verilog, Xschem schematics and verification results |
| `divider-report/`, `i2c-report/` | `report.json` and offline `report.html`, including the recorded hardware observations |

To generate only the TR-1um outputs, use the commands below. SPICE models and fabrication require the separate PDK and its terms. The compiler uses Apache-2.0. [License](../LICENSE) · [TR-1um environment](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript)

```bash
target/release/bio2rtl build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/tr-divider
target/release/bio2rtl build examples/i2c_gpio_2bit/i2c-gpio-hw.dis --build-dir build/tr-i2c
```

## 3. Connect Dabao and the ULX3S

Use one design at a time. Power down before changing wiring. On ULX3S revisions 3.0.8 and 3.1.8, J1 pin 1 has a square pad and pin 4 is ground. Check the revision on the reverse of the PCB and the FPGA marking at U1. Power each board from its own USB port and connect ground. Leave the power rails separate. With signal jumpers open, check that both the FPGA I/O bank and the Dabao signal levels are 3.3 V. Use a level shifter if necessary. Probe outputs with a high-impedance input. [ULX3S schematics](https://github.com/emard/ulx3s) · [Dabao pinout](https://baochip.github.io/dabao/pinout/)

| Signal | Dabao physical pin | ULX3S connector and FPGA pin | Connection |
|---|---|---|---|
| GND | 33 | J1-4 | Common ground |
| TICK or SCL | Divider 34 (PB4), I²C 27 (PB11) | J1-6, B11 | Dabao to FPGA |
| OUT or SDA | Divider output goes to the probe, I²C 26 (PB12) | J1-8, A10 | Divider OUT to channel 2. SDA is bidirectional and open drain. |
| RESET | External switch | J1-7, A11 | 10 kΩ to GND, momentarily connect to the ULX3S 3.3 V rail to reset. Active high. The divider resets with TICK stopped. The expander requires the board clock. |
| GPIO0, GPIO1 | Probe | J1-10, A9 and J1-12, B9 | Use weak pulls for input tests. |

### Clock Divider

1. Leave the signal jumpers open and power the ULX3S through its FTDI USB port. Detect the 85K device, record the file hashes and program volatile SRAM. With a Windows programmer launched from WSL, convert the bitstream path with `wslpath -w`.

   ```bash
   openFPGALoader -b ulx3s --detect
   sha256sum build/submission/{divider,i2c}/ulx3s-85/top.bit
   openFPGALoader -b ulx3s -m build/submission/divider/ulx3s-85/top.bit
   ```

2. Use the Dabao firmware that supplies the test-clock commands. Open `bio-loader --port PORT --console` with the actual run-mode port. Enter `test clock stop`, connect the signal jumpers, assert and release RESET, then enter `test clock start`.
3. Observe PB4 and OUT together. Count 16 input periods for four output periods. If the measured input is 2 Hz, expect 0.5 Hz output at 50% steady-state duty. Stop the clock and check that OUT holds. Restart, then stop and reset to repeat the test. Finish with `test clock stop`. These numbers are test expectations. The owner reported functional operation without frequency measurements, a waveform or the identity of the flashed file.

### I²C GPIO Expander

Power down both boards, change the wiring and disconnect the Dabao jumpers to the local BIO slave from SCL and SDA. Pull both bus lines up to 3.3 V. For short leads, 4.7 kΩ is a starting value. Check existing pull-ups and measure the rise time. Power up, program the expander into SRAM with the bus jumpers open, connect the bus and apply RESET.

```bash
openFPGALoader -b ulx3s -m build/submission/i2c/ulx3s-85/top.bit
```

Use the existing BaoProbe expander test application. Its firmware and the divider test-clock firmware are supplied separately. If loading the application from an existing BaoProbe project, `baoprobe run --no-monitor` from bootloader mode can overwrite the Dabao firmware. Find the run-mode serial port with `baoprobe ports`, then connect with `bio-loader --port PORT --console`. [BaoProbe](https://github.com/J-IMPACT/baoprobe) · [bio-loader](https://github.com/baochip/bio-loader)

| Console test | Expected result |
|---|---|
| `id` | Device ID 0x20 |
| `dir 0`, `out 2`, `out`, `in` | OUT and INPUT both read 0x02 with unloaded outputs. |
| `test` | Output sequence 0, 1, 2, 3, 0 |
| `dir 3`, `in` | INPUT reads 0x01 with GPIO0 weakly pulled high and GPIO1 weakly pulled low. |

The Xous master is configured for 400 kHz. Measure SCL and the bus rise times. Capture address 0x42, the repeated START, slave ACK and final master NACK. Write-protected registers and incorrect addresses have separate simulation checks. Hardware status remains **NOT_TESTED**.

## 4. Save or update evidence

Keep each deployment directory, tool versions, stage exit codes, observation JSON and waveforms together. For a new measurement, copy the observation record, enter only the observed values and record the SHA-256 of the file actually programmed. The following examples attach the supplied records. They write new JSON and HTML reports without rebuilding the circuits.

```bash
target/release/bio2rtl report-hardware build/submission/divider \
  --record tests/deploy/hardware/divider.json -o build/divider-observed
target/release/bio2rtl report-hardware build/submission/i2c \
  --record tests/deploy/hardware/i2c.json -o build/i2c-observed
```

The archived BIO reference is `7e9c9615e1c900c7ddae1c4645a87078b217abc3`. The development proof suites have their own RTL and tool prerequisites. To export the compiler, demos and public reports from a Git checkout, run `tools/package_hackathon_source.sh HEAD bio2rtl-submission-source.tar.gz`. [Proof workflows](../.github/workflows) · [BIO reference](https://github.com/baochip/bio-sim)
