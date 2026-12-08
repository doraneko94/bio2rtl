# bio2rtl

**Prototype on Baochip, Deploy Anywhere.** bio2rtl generates synthesizable, vendor-independent SystemVerilog and TR-1um circuits from BIO machine code. The submission demonstrates FPGA deployment on the ULX3S (Lattice ECP5 85K). Both the Clock Divider and I²C GPIO Expander reached place-and-route and bitstream generation. The owner confirmed the divider on hardware with Dabao. The expander hardware test is NOT_TESTED. [Technical guide](docs/FPGA_RELEASE.md) · [Reproduce both designs](docs/FPGA_REPRODUCTION.md)

日本語: [README_ja.md](README_ja.md)

Repository file guide: [FILE_GUIDE.md](FILE_GUIDE.md) / [日本語](FILE_GUIDE_ja.md)

bio2rtl compiles the machine instructions in a Baochip BIO listing to dedicated logic. Each proof and board test has its own input, reset and timing conditions.

The inputs are the instruction bytes in a Baochip `bio-sim` disassembly (`.dis`) and the associated `bio2rtl.toml`. The same BIO program can produce the following outputs.

| Purpose | Command | Main outputs |
|---|---|---|
| Implement on FPGA | `bio2rtl deploy` | Synthesizable SystemVerilog. Selecting the ULX3S 85K and running its FPGA tools also produces a bitstream. |
| Map to TR-1um | `bio2rtl build` | Standard-cell structural Verilog and Xschem schematics. Enable `[physical_support]` to include POR and I/O circuits. |
| Extract specifications with bio2spec and compare devices | `bio2rtl deploy --requirements …` | JSON and HTML with design specifications, external product requirements and the reasons for each candidate decision. |

## Install the compiler

From the repository root, install the compiler with stable Rust and put Cargo's installation directory on your `PATH`. The executable contains the TR-1um cell tables, support schematics and example C sources. It can compile a disassembly and verify the generated circuit independently of the build checkout.

```sh
cargo install --locked --path . --bin bio2rtl
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
```

## Build an FPGA bitstream for the ULX3S

Set up Yosys, nextpnr-ecp5 and ecppack using the [FPGA tool instructions](docs/FPGA_REPRODUCTION.md). Run the command from the repository root with a new output directory.

```bash
bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --board ulx3s-85 --run-tools -o build/ulx3s-divider
```

`build/ulx3s-divider/core.sv` is the vendor-independent RTL. Under `ulx3s-85/` you will find the board wrapper `top.sv`, pin constraints `pins.lpf` and routed bitstream `top.bit`. The divider uses 3 LUT4s and 3 flip-flops on the ULX3S. The I²C GPIO Expander also has a bitstream. Its hardware test is pending. [Build both designs, program SRAM and test with Dabao](docs/FPGA_REPRODUCTION.md)

## How bio2spec selects chip candidates

bio2spec runs as part of `bio2rtl deploy`. This example extracts the design specification from the BIO machine code and pin configuration and compares it with supplied product requirements. It can run without FPGA tools.

```bash
bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --requirements technology/deployment/divider.json \
  --device-db technology/deployment/devices.json -o build/divider-spec
```

Open `build/divider-spec/report.html` in a browser or read `report.json` in the same directory.

| JSON field | Clock Divider example |
|---|---|
| `specification` | TICK is input GPIO16 and OUT is push-pull output GPIO18. The report includes state variables, operations and events. The TR-1um core uses 12 cells in this implementation. The minimum resource requirement is unknown (`null`). |
| `product_requirements` | The example requirements file specifies 3.3 V, a rising input edge and division by four. No minimum operating frequency is specified. |
| `candidates` | Each of the 11 catalog entries has a qualification decision, required adaptations, reasons and outstanding checks. |

For each chip, `candidates[].comparisons` gives the design demand or measured usage, the candidate value, units, comparison rule, outcome and source fields. For the divider, the analysis finds two signal pins. Selecting a board adds one external reset. The selector compares the chip’s GPIO count with the larger of the design pin count and the user’s `min_signal_pins`. Set that minimum to 7 and the ATtiny402 becomes `INCOMPATIBLE` because it has 6 GPIOs.

| Design and candidate | Values used by the selector | Decision for this criterion |
|---|---|---|
| Divider on ATtiny402 | 2 analyzed signal pins, or 3 with board reset, versus 6 catalog GPIOs | Fits the pin count. Firmware, pin multiplexing and worst-case response time still require verification. |
| Divider using SN74HC393 | The product requires division by 4 on rising edges. The counter offers ratios 2, 4, 8 and 16 on falling edges. | The ratio matches. A substitute circuit must adapt the clock edge and verify the output sequence after reset. |
| Divider on ULX3S 85K | The routed design uses 3 of 83,640 FF sites and 6 of 83,640 combinational sites. | Fits this device in the recorded run. The owner confirmed divider operation. External pin speed limits remain unmeasured. |
| I²C expander on TCA9534 | Product requires 400,000 Hz; catalog ceiling is 400,000 Hz. Product address is 0x42; the chip supports 0x20–0x27. | Meets the bus ceiling. The address conflicts with the existing host contract, so direct substitution is incompatible. Adapting the host also requires handling register, ID and reset differences. |

The selector checks constraints individually and assigns a compatibility verdict. It does not compute a weighted score. One successful comparison establishes only that criterion. Missing capabilities are `UNKNOWN`; limits exceeded by the requirement are `CONFLICT`. A candidate becomes `CONFIRMED` only with evidence covering function, pin timing, electrical behavior and hardware for the exact design and product contract. The report does not translate an FPGA flip-flop count into MCU execution time.

[Product requirements](technology/deployment/divider.json) · [Divider report](docs/release-candidate/divider/report.html) · [I²C report](docs/release-candidate/i2c/report.html)

## TR-1um example

```bash
bio2rtl check examples/set_after_3_rises/set_after_3_rises.dis
bio2rtl build examples/set_after_3_rises/set_after_3_rises.dis --build-dir build/counter
```

The generated Verilog is in `build/counter/set_after_3_rises.structural.v`, the schematics are in `build/counter/xschem/`, and the build result is in `build/counter/report.json`. The compiler runs all 48 production stages in Rust. Python is used by the optional compatibility package, the frozen reference for differential tests, and the external C toolchain when Zig is installed via pip. To use the historical Python import and command interfaces, install the optional package with `python -m pip install -e .` and set `BIO2RTL_RUST_FRONTEND` to the absolute path of the Rust executable.

Prepare the SPICE model includes for the installed PDK with `bio2rtl prepare-local-models build/counter/spice/set_after_3_rises_core.spice`. The command uses `PDK_ROOT` and `PDK` and defaults to `~/pdk/TR-1um`. The historical `prepare_local_models.py` export forwards to the installed `bio2rtl` command, or to the executable selected by `BIO2RTL_RUST_FRONTEND`.

## Run the TR-1um demo from C source

The standard TR-1um development environment is the **OpenSUSI-TR10 WSL image** distributed through the ISHI-kai [`OpenEDA-PDK_SetupScript`](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript) project.

### 1. Register the WSL image

Download the image described as **“Image for WSL version of OpenSUSI-TR10 (Tokai Rika)”** in the `OpenEDA-PDK_SetupScript` README, then register it from Windows PowerShell.

```powershell
wsl --import-in-place ubuntu2204_ishi-kai_EDA .\ubuntu2204_ishi-kai_EDA\ext4.vhdx
wsl -d ubuntu2204_ishi-kai_EDA
```

### 2. Clone bio2rtl

Run inside WSL:

```bash
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

### 3. Prepare the environment

```bash
bash tools/setup_bio2rtl_env.sh
source .venv/bin/activate
```

`setup_bio2rtl_env.sh` installs the Rust executable in `.venv/bin`, the Zig package in the same virtual environment, and RISC-V `objdump` for the external C toolchain. If Baochip's official `bio-sim` is not present at `../bio-sim`, the script clones it there.

### 4. Compile an example

```bash
bio2rtl run-bio-sim-example ../bio-sim set_after_3_rises
```

The command runs this flow:

```text
main.c → bio-sim → .dis → bio2rtl → TR-1um circuit
```

To run all five bundled examples from C source:

```bash
bio2rtl run-bio-sim-example ../bio-sim --all
bio2rtl check-example-signals
```

## Bundled examples

| Example | Behavior | TR-1um core size |
|---|---|---:|
| `set_after_3_rises` | Hold `OUT=1` after the third `TICK` rising edge | 16 cells |
| `clock_divider_by4_75pct` | Periodic output that is high for three of four states | 11 cells |
| `serial_pattern_1101` | Emit the serial pattern `1101` | 29 cells |
| `clock_divider_by4` | Divide-by-4 waveform with 50% duty | 12 cells |
| `i2c_gpio_2bit` | I2C-controlled 2-bit GPIO expander | 122 cells |

The BIO C source is under `examples/<name>/bio_sim/main.c`. The bundled `.dis` files are under `examples/<name>/`.

## Compile your own BIO program

### 1. Generate a `.dis` file with `bio-sim`

Place the BIO C source at `bio-sim/sw/<module>/main.c`.

```bash
cd ../bio-sim/sw
python -m ziglang build "-Dmodule=<module>"
```

For `my_module`, the output is normally:

```text
../bio-sim/sw/my_module/my_module.dis
```

Return to the bio2rtl repository:

```bash
cd ../../bio2rtl
```

### 2. Describe the external I/O in `bio2rtl.toml`

bio2rtl derives the internal behavior from the `.dis` file. The project TOML specifies the external pin-to-BIO-GPIO mapping, the external event source that advances the state machine, and whether physical support circuits are required.

This example uses BIO GPIO16 as `TICK` and GPIO18 as `OUT`:

```toml
schema = "bio2rtl-project-v1.1"
program = "my_module.dis"
name = "my_project"

[[io]]
name = "TICK"
gpio = 16
support = "direct"

[[io]]
name = "OUT"
gpio = 18
support = "gpio_o"

[clock]
mode = "io_edges"
source = "TICK"

[physical_support]
technology = "TR-1um"
```

| TOML field | Meaning |
|---|---|
| `program` | `.dis` file to compile |
| `name` | Project name |
| `[[io]].name` | External pin name |
| `[[io]].gpio` | BIO GPIO number |
| `[[io]].support` | `auto`, `direct`, `sda_io`, `gpio_io`, or `gpio_o`; default is `auto` |
| `[clock].mode` | `io_edges` / `event-equivalent`, or `timing-equivalent` for autonomous fixed-Quantum PWM |
| `[clock].source` | External GPIO event source or an explicit PWM time-reference input |
| `[physical_support]` | Enables POR/I/O support and full-chip generation |

I/O direction is inferred from the `.dis` behavior. With `support=auto`, bio2rtl selects a support circuit that matches the inferred I/O role. An explicit support setting that conflicts with the inferred role causes the build to fail.

Event circuits use the named external GPIO to advance state. A fixed-Quantum PWM can use an explicit time-reference clock. Each build publishes `circuit_specification.md` and `circuit_specification.json` with proof scope, conditions, TR-1um area and measured resources. A single-core GPIO cycle profile accepts a cold APB boot followed by an idle host and externally driven chip resets. [Timing verification and PWM example](docs/VERIFICATION.md)

The `bio2rtl analyze-sampling` command uses the official RTL to find the shortest and longest intervals between GPIO reads across arbitrary input histories. [Usage and proof scope](docs/VERIFICATION.md)

### 3. Generate the TOML with `bio2rtl init`

```bash
bio2rtl init <path-to-program.dis> --io TICK=16 --io OUT=18 --clock TICK -n my_project
```

Use `--core-only` when you only need the standard-cell core:

```bash
bio2rtl init <path-to-program.dis> --io TICK=16 --io OUT=18 --clock TICK -n my_project --core-only
```

See all options with:

```bash
bio2rtl init --help
```

### 4. Check and build

```bash
bio2rtl check <path-to-program.dis>
bio2rtl build <path-to-program.dis>
```

`check` validates the `.dis`, TOML, GPIO assignments, clock source, and support settings. `build` runs semantic analysis, circuit optimization, TR-1um mapping, verification, and netlist/Xschem generation.

If the TOML is not beside the `.dis` file, pass it explicitly:

```bash
bio2rtl build <path-to-program.dis> -c path/to/bio2rtl.toml
```

## Generated artifacts

Files produced by the TR-1um `build` command:

| File | Content |
|---|---|
| `build/<project>.structural.v` | Structural Verilog mapped to TR-1um standard cells |
| `build/xschem/<project>_core.sch` | Routed canonical core schematic |
| `build/xschem/<project>_core.sym` | Core symbol |
| `build/xschem/<project>_tb.sym` | Testbench symbol |
| `build/GLOBAL_SEMANTIC_MAP_PROOF.json` | Semantic mapping proof |
| `build/SELECTED_PHYSICAL_MAP_PROOF.json` | Proof for the selected physical mapping |

When `[physical_support]` is enabled, the build also emits:

| File | Content |
|---|---|
| `build/xschem/<project>_fullchip.sch` | Core + POR + I/O support schematic |
| `build/xschem/<project>_fullchip.sym` | Full-chip symbol |
| `build/xschem/support/` | Support circuits used by the project |

v1.2.1 does not generate `*_manual.sch` or `*_core_phy.*`. The TR-1um standard-cell core has one canonical Xschem representation: `*_core.sch`.

## Core-only builds

Remove `[physical_support]` from the TOML to generate only the TR-1um standard-cell core.

Semantic analysis, TR-1um mapping, core schematic generation, and mapping proofs still run. POR, `sda_io`, `gpio_io`, `gpio_o`, and the full-chip schematic are not generated.

In v1.2.1, core mapping no longer depends on the physical-support recipe library. Given the same `.dis` and I/O configuration, enabling or disabling physical support does not change the canonical core logic.

## TR-1um physical support

Add the following section to connect POR and the required I/O support circuits:

```toml
[physical_support]
technology = "TR-1um"
```

The current support circuits are stored under `technology/tr1um_hand_support_v1/`.

| Circuit | Used for | Main implementation |
|---|---|---|
| `por.sch` | Power-on reset | RR: W=2.8 µm / L=60 µm ×8, CSIO: 110 × 110 µm ×4, INV_X2, BUF_X4 |
| `sda_io.sch` | Open-drain output with pin input | BUF_X1, BUF_X2, BUF_X4, NMOS: W=30 µm / L=1 µm / m=9 |
| `gpio_io.sch` | Push-pull output with readback | NAND2, AND2_X1, BUF_X1, BUF_X2, PMOS: W=30 µm / L=1 µm / m=27, NMOS: W=30 µm / L=1 µm / m=9 |
| `gpio_o.sch` | Push-pull output without readback | NAND2, AND2_X1, PMOS: W=30 µm / L=1 µm / m=27, NMOS: W=30 µm / L=1 µm / m=9 |

The I/O connections are:

| I/O role | Connection |
|---|---|
| Ordinary input | External pin directly to the core input |
| Open-drain | `PAD` to the external pin, `IN` to the core input, `LOW` to drive-low control |
| Push-pull / bidirectional with readback | `gpio_io`; `INPUT_VALUE` returns the pad state to the core |
| Push-pull without readback | `gpio_o`; `OUT/OUT_B` carry output data and `DIR/DIR_B` control output-enable |

`i2c_gpio_2bit` uses `direct` for SCL, `sda_io` for SDA, and `gpio_io` for GPIO0/1.

The current `fullchip` output covers the digital core, POR, and I/O support. ESD and pad-ring generation are outside the current scope.

## Compiler flow

bio2rtl analyzes the relation between external I/O events and internal state in the `.dis` program, then constructs dedicated state and combinational logic. The main stages are:

- **Feasible symbolic execution / event semantics**: extract executable branches and I/O events
- **Reachable-state reduction**: remove unreachable states
- **State quotienting / storage reduction**: merge externally equivalent states and determine required storage
- **Architecture recovery**: recover counters, shift registers, FSMs, latches, and GPIO data/direction state
- **Boolean minimization**: minimize logic over care/don't-care conditions
- **Global logic sharing**: share logic across outputs
- **Dead-cone elimination**: remove combinational logic that affects neither retained state nor external outputs
- **TR-1um mapping**: map the resulting logic to TR-1um standard cells
- **Semantic/physical proof**: check the correspondence between the semantic model and the selected mapped circuit

The compiler flow is not tied to I2C. The bundled examples cover edge counting, periodic waveforms, a serial pattern, and an I2C GPIO expander through the same compiler path.

## TR-1um backend verification scope (v1.2.1)

The TR-1um regression uses Baochip BIO `.dis` programs for small circuits whose state advances on external I/O edges.

The generic whole-equivalence proof targets the B20 range, where the reachable semantic state space is approximately `2^20 = 1,048,576` states or less. This is not a 20-flip-flop physical limit. Source register width or the generated storage count may exceed 20 bits when the reachable semantic state space remains within B20.

The build stops when it encounters an unsupported instruction, an I/O role that cannot be resolved uniquely, or a proof contradiction.

## Verification

The v1.2.1 release regression checks all five bundled examples through configuration validation, full build, mapping proofs, and Xschem audits. The four simple examples are simulated directly from the generated standard-cell netlists and compared with their expected output sequences. The I2C example runs directed transactions for ACK, GPIO write/read, consecutive reads, and wrong-address NACK, then checks the final mapping proofs.

Run the regression from the bundled `.dis` files with:

```bash
make release-regression
```

To regenerate the `.dis` files from the BIO C sources in the standard WSL environment:

```bash
bio2rtl run-bio-sim-example ../bio-sim --all
bio2rtl check-example-signals
```

See [`docs/VERIFICATION.md`](docs/VERIFICATION.md) for the detailed checks.

## Intended use

Prototype an I/O function in C on Baochip. Once the pin behavior is established, use its BIO machine code to generate portable FPGA RTL or a dedicated TR-1um circuit. The bio2spec report shows which candidate devices meet the known requirements and which need further testing.

## License

bio2rtl is licensed under the Apache License 2.0.

Using bio2rtl does not by itself apply Apache-2.0 to user-generated circuits. Third-party PDK/IP remains subject to its own license terms.
