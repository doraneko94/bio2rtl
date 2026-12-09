# bio2rtl & bio2spec

[日本語](README_ja.md)

**Start the design on Baochip.** Implement the function you need in a BIO program and test it on the board. Once its behavior is right, use **bio2rtl** to turn that program into a dedicated FPGA or ASIC circuit. Use **bio2spec** to decide whether a cheaper or less capable chip could deliver the same function, and what you would have to change or measure before adopting it.

Both tools start with the instruction bytes in a BIO disassembly (`.dis`) and a project file (`bio2rtl.toml`) that identifies the external pins. bio2rtl extracts events, state and output updates and generates logic and storage for the function. bio2spec runs inside `bio2rtl deploy`. It combines the analysis with product requirements such as voltage, protocol and response time, then compares them with a sourced device catalog.

## What comes out?

Take a divide-by-four program with an input on BIO GPIO16 and an output on GPIO18. Each figure below comes from a run of that program.

### ASIC circuit

Structural Verilog, SPICE, Xschem schematics and a cell count. The figure shows one resettable flip-flop in the generated core. The core uses **12 TR-1um cells, 42,862.22 µm²**. Including reset and I/O support gives 16 cells, 51,526.06 µm².

![Detail of a resettable flip-flop in the generated TR-1um schematic](docs/figures/divider-tr1um.svg)

[View the complete 12-cell schematic](docs/figures/divider-tr1um-core.svg)

### FPGA circuit

Synthesizable SystemVerilog, a board wrapper, pin constraints and a bitstream. The ULX3S implementation uses **3 LUT4s and 3 flip-flops**. The figure shows the two pins in RTL simulation after reset. The owner also confirmed divider operation on a ULX3S driven by Dabao.

![Simulated TICK and OUT over four milliseconds, showing four input periods per output period](docs/figures/divider-rtl-trace.svg)

### Chip replacement assessment

Offline HTML and JSON show the demand, device limit, result and source for each check. The divider needs **2 signal pins** and the ATtiny402 has **6 GPIOs**. Requiring **7** pins for the product rules out this part with the same BIO program.

![ATtiny402 six-pin capacity against the two-pin design and a seven-pin product requirement](docs/figures/divider-device-pins.svg)

FPGA resources and standard-cell area describe these implementations. bio2spec leaves missing capabilities and unmeasured limits visible. It does not generate MCU firmware, quote prices or claim that a smaller part is a qualified substitute. [Divider results](docs/release-candidate/divider/report.json) · [I²C expander results](docs/release-candidate/i2c/report.json)

## Choose the WSL environment

| Demo | Environment on Windows |
|---|---|
| [**ASIC with TR-1um**](#demo-asic) | **Use the ISHI-kai OpenSUSI-TR10 WSL image.** It supplies the matching PDK, Xschem libraries and EDA tools. |
| [**FPGA on ULX3S**](#demo-fpga) | A **regular Ubuntu 24.04 WSL** installation with Rust, Verilator and the ECP5 tools is sufficient. |
| [**Chip replacement assessment**](#demo-bio2spec) | A **regular Ubuntu WSL** installation with Git, a C linker and Rust is sufficient. You can start here without an FPGA board or FPGA tools. |

For TR-1um, download **Image for WSL version of OpenSUSI-TR10 (Tokai Rika)**. Extract it to its permanent location. From PowerShell in the directory containing the extracted `ext4.vhdx`, register it once and start the distribution. If it is already registered, use its existing name and login. [ISHI-kai image and login instructions](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image)

```powershell
wsl --import-in-place bio2rtl-tr1um .\ext4.vhdx
wsl -d bio2rtl-tr1um -u ishi-kai
```

For FPGA or chip selection, open your Ubuntu WSL terminal. On a new Windows installation, run `wsl --install -d Ubuntu-24.04` from Administrator PowerShell and complete Ubuntu's initial setup. [Microsoft WSL installation guide](https://learn.microsoft.com/en-us/windows/wsl/install)

In the distribution you selected, build the same Rust CLI. Run the rustup installer if stable Rust is missing. The recorded builds used Rust 1.100.1. Run the demos below **from the repository root**, with fresh output directories. The executable listings and configurations for both designs are included.

```bash
sudo apt update
sudo apt install -y git curl build-essential
if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  . "$HOME/.cargo/env"
fi

git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
cargo build --release --locked --bin bio2rtl
```

<a id="demo-asic"></a>

## Demo 1 · Generate a TR-1um ASIC circuit

In the **ISHI-kai image**, check the divider listing against the decoded machine code and build the dedicated circuit.

```bash
target/release/bio2rtl check examples/clock_divider_by4/clock_divider_by4.dis
target/release/bio2rtl build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/readme-asic
ls build/readme-asic/{clock_divider_by4.structural.v,spice/clock_divider_by4_core.spice,xschem/clock_divider_by4_fullchip.sch}
```

Open the full-chip schematic to see the core, power-on reset and output driver. The two conditional links below support images in which the installed symbol directories use the older IP62 names. They are local to this generated project.

```bash
(
  cd build/readme-asic/xschem
  root="${PDK_ROOT:-$HOME/pdk}"
  if [ -d "$root/libs.tech/xschem" ]; then lib="$root/libs.tech/xschem"; else lib="$root/${PDK:-TR-1um}/libs.tech/xschem"; fi
  if [ -d "$lib/IP62_5_stdcell" ] && [ ! -e "$lib/TR-1um_5_stdcell" ] && [ ! -e TR-1um_5_stdcell ]; then ln -s "$lib/IP62_5_stdcell" TR-1um_5_stdcell; fi
  if [ -d "$lib/IP62LIB" ] && [ ! -e "$lib/TR-1umLIB" ] && [ ! -e TR-1umLIB ]; then ln -s "$lib/IP62LIB" TR-1umLIB; fi
  xschem --rcfile xschemrc.bio2rtl clock_divider_by4_fullchip.sch
)
```

The netlist and schematic are design outputs. ASIC fabrication and silicon measurements are pending. To compile fresh input from C with the official bio-sim toolchain, follow the TR-1um setup instructions. [C toolchain setup](docs/SETUP.md) · [Schematic outputs](docs/XSCHEM_OUTPUTS.md) · [TR-1um PDK](https://github.com/OpenSUSI/TR-1um)

<a id="demo-fpga"></a>

## Demo 2 · Build the ULX3S bitstreams

In **regular Ubuntu WSL**, install the FPGA tools. The reproduction run used Verilator 5.020 and the pinned YoWASP packages below. The Python environment runs these external tools. The Rust compiler uses its bundled logic data and needs no local TR-1um PDK for this demo. [Verilator installation and tagged builds](https://verilator.org/guide/latest/install.html) · [YoWASP ECP5 tools](https://pypi.org/project/yowasp-nextpnr-ecp5/)

```bash
sudo apt install -y verilator python3-venv
verilator --version
python3 -m venv build/fpga-tools
. build/fpga-tools/bin/activate
python -m pip install 'yowasp-yosys==0.71.0.0.post1285' 'yowasp-nextpnr-ecp5==0.11.1.0.post826' 'yowasp-runtime==1.96' 'wasmtime==47.0.1'
export YOSYS=yowasp-yosys NEXTPNR_ECP5=yowasp-nextpnr-ecp5 ECPPACK=yowasp-ecppack
export BIO2RTL_PROOF_YOSYS=yowasp-yosys VERILATOR=verilator

tools/reproduce_fpga.sh "$PWD/build/readme-fpga" ulx3s-85
python3 tests/deploy/verify_reproduction.py build/readme-fpga
```

This runs the normal CLI on the divider and the two-bit I²C GPIO expander. It simulates their pins, runs the divider event proof, synthesizes, places and routes for **LFE5U-85F-6BG381C**, and packs both bitstreams. The checker compares the hashes, resources, timing and proof scope with the recorded runs.

| Under `build/readme-fpga/` | Clock Divider | I²C GPIO Expander |
|---|---|---|
| Vendor-independent functional RTL | `divider/core.sv` | `i2c/core.sv` |
| Board image | `divider/ulx3s-85/top.bit` | `i2c/ulx3s-85/top.bit` |
| Synthesis use | 3 LUT4, 3 FF, 0 BRAM | 165 LUT4, 49 FF, 0 BRAM |
| Hardware observation in the report | Owner confirmed function with Dabao. Flashed hash and numerical measurements were not reported. | **NOT_TESTED** |
| Offline report | `divider-report/report.html` | `i2c-report/report.html` |

The board subdirectory also contains `top.sv`, `pins.lpf`, `stages.tsv` and `route.json`. Another FPGA needs its own wrapper, I/O buffers, pin and clock constraints, electrical settings and target verification.

<details>
<summary>Optional bench test with Dabao and ULX3S</summary>

Use the FTDI USB port on ULX3S. Check the 85K marking on U1 and the PCB revision. The connections below apply to revisions 3.0.8 and 3.1.8. J1 pin 1 has a square pad. Change wiring with power off, power each board from its own USB port, use common ground and confirm 3.3 V I/O before connecting signals. Leave supply rails separate. Run openFPGALoader 1.2.0 on the computer with USB access. To use a Windows installation from WSL, pass the bitstream path converted by `wslpath -w`. [Programmer](https://trabucayre.github.io/openFPGALoader/guide/install.html) · [ULX3S schematics](https://github.com/emard/ulx3s) · [Dabao pinout](https://baochip.github.io/dabao/pinout/)

| Signal | Dabao or probe | ULX3S |
|---|---|---|
| GND | Pin 33 | J1-4 |
| TICK / SCL | Divider pin 34 (PB4) / I²C master pin 27 (PB11) | J1-6 (B11) |
| OUT / SDA | Divider OUT to high-impedance probe / I²C master pin 26 (PB12) | J1-8 (A10) |
| RESET | 10 kΩ to ground, momentary switch to ULX3S 3.3 V | J1-7 (A11), active high |
| GPIO0 / GPIO1 | Probe or weak pulls for input tests | J1-10 (A9) / J1-12 (B9) |

With signal jumpers open, detect the device and program SRAM. Use the bitstream for the circuit currently under test.

```bash
openFPGALoader -b ulx3s --detect
openFPGALoader -b ulx3s -m build/readme-fpga/divider/ulx3s-85/top.bit
```

**Divider.** Use the Dabao firmware providing `test clock start` and `test clock stop`. Connect to its run-mode port with `bio-loader --port PORT --console`. Stop the source, connect PB4 to TICK, assert and release RESET, then start the clock. Count 16 input periods over four output periods. With a measured 2 Hz input, expect 0.5 Hz output and 50% steady-state duty. Stop and verify that OUT holds, restart, then stop and reset again. The divider can reset with TICK stopped. [bio-loader](https://github.com/baochip/bio-loader)

To check the original program on Dabao alone, power down, disconnect the FPGA, connect PB4 (pin 34) to PC0 (pin 14) and move the output probe to PC2 (pin 11). Load the divider binary with the following command, substituting the actual serial port for `PORT`. Use the same console clock and period-count test.

```bash
bio-loader --port PORT --code build/readme-fpga/divider/program.bin --quantum 1MHz --pads PC0,PC2 --console
```

**Expander.** Power down and change the wiring. Disconnect the local BIO slave from both master lines. Use a pull-up on each bus line to 3.3 V (4.7 kΩ is a starting point for short wires). With the bus jumpers open, program SRAM, then connect the bus and reset with the 25 MHz board clock running.

```bash
openFPGALoader -b ulx3s -m build/readme-fpga/i2c/ulx3s-85/top.bit
```

In the BaoProbe expander test application, `id` should return `0x20`. Run `dir 0`, `out 2`, `out`, `in` and expect readback `0x02` with unloaded outputs. `test` cycles through 0, 1, 2, 3, 0. Use a bus analyzer to check address `0x42`, repeated START, ACK and final NACK. The master is configured for 400 kHz. The two Dabao test applications are separate from the FPGA build. Record the actual flashed hash, conditions and measurements when available. [BaoProbe](https://github.com/J-IMPACT/baoprobe) · [Hardware observation format and report-only import](tests/deploy/hardware)

To attach an observation without rebuilding, copy the appropriate record, enter the measurements, and run the following command with that record and a new output directory.

```bash
target/release/bio2rtl report-hardware build/readme-fpga/divider \
  --record tests/deploy/hardware/divider.json -o build/readme-observed
```

</details>

<a id="demo-bio2spec"></a>

## Demo 3 · Evaluate replacement chips with bio2spec

In **regular Ubuntu WSL**, run the Rust CLI alone. Open the resulting `build/readme-spec/report.html` locally. The corresponding JSON exposes the same criteria under `candidates[].comparisons`. The first table has one row per chip. Column headers give the required values. Each cell shows the chip specification and its result (✓ fits, × conflict, ? unknown).

```bash
target/release/bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --requirements technology/deployment/divider.json --device-db technology/deployment/devices.json -o build/readme-spec
sed '/"function":/a\  "min_signal_pins": 7,' technology/deployment/divider.json > build/divider-7-pins.json
target/release/bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --requirements build/divider-7-pins.json --device-db technology/deployment/devices.json -o build/readme-spec-7
target/release/bio2rtl deploy examples/i2c_gpio_2bit/i2c-gpio-hw.dis \
  --requirements technology/deployment/expander.json --device-db technology/deployment/devices.json -o build/readme-spec-i2c
```

The demo declares `binary-divider`, a ratio of 4 and a rising input edge in `divider.json`. bio2spec reads the pin counts from the design and the function from `--requirements`. Demo 2 separately proves the RTL output sequence `1, 0, 0, 1` repeats after reset. For a custom BIO, supply its function and properties, and give `--device-db` a catalog of ICs that implement that function. Without a declared function, fixed-function compatibility is unknown. Both demos specify 3.3 V I/O.

| Candidate | What changed or matched? | What you can decide |
|---|---|---|
| ATtiny402, divider | 2 signals ≤ 6 GPIOs in the first report. Product minimum 7 > 6 in the second. Selecting the ULX3S board in Demo 2 adds a reset pin, taking the interface to 3. | The original pin budget fits but firmware and worst-case response time need validation (`CONDITIONAL`). The seven-pin requirement yields `INCOMPATIBLE`. |
| SN74HC393, divider | The 4:1 ratio is available. The chip counts falling edges and the product specifies rising edges. | Clock polarity must be adapted and the output phase after reset verified. |
| TCA9534, expander | The requested 400 kHz equals the catalog ceiling. The product address is `0x42` and the chip accepts `0x20–0x27`. | A direct swap is incompatible. Adapting the host also requires register, ID and startup changes. |

The report distinguishes **design analysis** (I/O and state), **implementation results** (routed FPGA use and mapped ASIC area) and **external requirements** (bus rate, maximum latency, voltage and protocol). Each comparison records both values, origins, units, rule and result. The table verdict (`screening`) is candidate, excluded, needs data or qualified. Overall `status` records qualification of the complete contract. `interface_fit` shows whether the current interface can be used (A), needs adaptation (B), exceeds a capability (C), or lacks evidence (D). A successful pin or speed check alone cannot qualify a product. [11 device profiles and sources](technology/deployment/devices.json) · [Divider requirements](technology/deployment/divider.json) · [Expander requirements](technology/deployment/expander.json)

## Verification and further use

The divider's portable RTL passed the event proof. The archived BIO comparison uses a projected reference model after initialization, one 1 MHz core, two-stage GPIO synchronization, no later host traffic and input High and Low times of at least 128 µs. The projection is only partially justified against the full RTL. The separate startup comparison failed. For I²C, pin simulations exercise ACK, SDA release and bus timing. Arbitrary-duration equivalence to official BIO and the board test are pending. Formal equivalence after FPGA routing, physical pin speed limits and ASIC silicon timing are also unverified. Wide-program startup (L4) remains `UNKNOWN` and some BIO instructions lack the required proof. [Proof scopes and hashes](docs/release-candidate/qualification.json) · [Verification guide](docs/VERIFICATION.md)

For your own program, place its executable listing beside a project TOML, declare its external GPIOs and event or time source, then use the same commands. In the ISHI-kai image, `make release-regression` checks the five bundled event designs. Rust tests run with `cargo test --all-features --all-targets --locked`. [Project settings](docs/TOML.md) · [CLI](docs/CLI.md) · [Examples](examples) · [Apache-2.0 license](LICENSE)
