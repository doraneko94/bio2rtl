# Build a BIO example from C

The C programs use the BIO register interface in the official `bio.h`. The builds below use [baochip/bio-sim at 7e9c961](https://github.com/baochip/bio-sim/tree/7e9c9615e1c900c7ddae1c4645a87078b217abc3) and Zig 0.16.0.

## Sampled examples

| Circuit | Editable source | Published assembly | Linked bytes, C / assembly | Settled DATA/OE observations per image |
|---|---|---|---:|---:|
| Counter with capture | [main.c](counter_capture_8bit/bio_sim/main.c) | [program.S](counter_capture_8bit/program.S) | 98 / 160 | 574 |
| Serial-input pulse-density modulator | [main.c](serial_pdm_8bit/bio_sim/main.c) | [program.S](serial_pdm_8bit/program.S) | 116 / 172 | 286 |
| Parallel-input pulse-density modulator | [main.c](performance/pulse_density_8bit/bio_sim/main.c) | [program.S](performance/pulse_density_8bit/program.S) | 100 / 156 | 125 |
| Saturating integrator | [main.c](performance/saturating_integrator_8bit/bio_sim/main.c) | [program.S](performance/saturating_integrator_8bit/program.S) | 128 / 192 | 125 |
| Serial mailbox | [main.c](performance/serial_mailbox_8bit/bio_sim/main.c) | [program.S](performance/serial_mailbox_8bit/program.S) | 112 / 168 | 186 |
| Integrator with the USB-pin test mapping | [main.c](performance/fixtures/usb_integrator/bio_sim/main.c) | [program.S](performance/fixtures/usb_integrator/program.S) | 144 / 244 | 125 |

From the bio2rtl repository root in WSL, prepare a [pinned bio-sim checkout](../docs/REBUILD.md#sim), then run the following commands in a Python environment with `ziglang==0.16.0` and GNU RISC-V binutils available. Choose the directory containing the source you want to build.

```bash
BIO_SIM="$PWD/build/practical-bio-sim"
EXAMPLE=examples/counter_capture_8bit
NAME=$(basename "$EXAMPLE")
mkdir -p "$BIO_SIM/sw/$NAME"
cp "$EXAMPLE/bio_sim/main.c" "$BIO_SIM/sw/$NAME/main.c"
(cd "$BIO_SIM/sw" && python -m ziglang build -Dmodule="$NAME")
ls "$BIO_SIM/sw/$NAME"/"$NAME".{rs,bin,dis}
```

The `.rs` contains the Xous assembly macro, the `.bin` is the linked BIO program, and the `.dis` is its annotated disassembly. To select commercial ICs directly from the C build, run the following from the bio2rtl root. Use a new output directory for each run.

```bash
cargo build --release --locked
target/release/bio2rtl spec "$BIO_SIM/sw/$NAME/$NAME.dis" -o "build/from-c/$NAME/spec"
python examples/performance/wiring.py "build/from-c/$NAME/spec/report.json" "build/from-c/$NAME/wiring.md"
```

Open `build/from-c/$NAME/spec/report.html` and select **Discrete IC solutions**. The whole design includes the bill of materials, numbered package pins and operating conditions. The optional last command exports the wiring table.

| C program | Complete design selected by `spec` | Packages |
|---|---|---:|
| Counter with capture | SN74HC393N, SN74HC273N, SN74HC04N | 3 |
| Serial-input PDM | SN74HC595N, 2 × CD74HC283E, SN74HC273N, SN74HC175N | 5 |
| Parallel-input PDM | 2 × CD74HC283E, SN74HC273N, SN74HC175N | 4 |
| Saturating integrator (both GPIO mappings) | 2 × CD74HC283E, 2 × SN74HC157N, SN74HC273N | 5 |
| Serial mailbox | SN74HC595N, SN74HC165N | 2 |

To simulate the new binary and generate a portable core from the same build:

```bash
VECTORS="$EXAMPLE/vectors.json"
if [ -f "$EXAMPLE/sequence.csv" ]; then VECTORS="$EXAMPLE/sequence.csv"; fi
python examples/simulate_demo.py "$BIO_SIM/sw/$NAME/$NAME.bin" "$VECTORS" \
  "$BIO_SIM/build/bio_sim" "build/from-c/$NAME/apb" --divider 500 --quantum-hz 50000
target/release/bio2rtl deploy "$BIO_SIM/sw/$NAME/$NAME.dis" -o "build/from-c/$NAME/rtl"
```

For all six inputs the regression compares the complete selected IC configuration with the published assembly result, including numbered wiring, external components and operating conditions. It also reassembles the Rust macro, checks the listing against the binary, runs the official BIO simulator on both images and proves equal sampled DATA and OE after restart for arbitrary sequences of sampled inputs. The physical IC match depends on the initialization and signal spacing in each report. The instruction-cycle timing proofs cover the assembly builds.

The [counter](../README.md#demo-fpga) and [serial PDM](serial_pdm_8bit/README.md) demos use the C builds. In both demos, `deploy -c project.toml` includes the divider, input synchronizers and GPIO connections in `core.sv`. Use `fpga/pins.lpf` for the physical pins. The commands above omit `-c` to generate a generic core with an external `sample_enable`.

| Demo | C listing and top module | C bitstream | Placement and routing |
|---|---|---|---|
| Counter | `counter.dis` → `counter` | [counter.bit](counter_capture_8bit/fpga/from-c/counter.bit) | [route.json](counter_capture_8bit/fpga/from-c/route.json) |
| Serial PDM | `serial_pdm.dis` → `serial_pdm` | [serial_pdm.bit](serial_pdm_8bit/fpga/from-c/serial_pdm.bit) | [route.json](serial_pdm_8bit/fpga/from-c/route.json) |

The demo directories in the walkthroughs are named `counter` and `serial_pdm`. The `NAME=$(basename "$EXAMPLE")` command above uses the longer example directory name, which also changes the default top module name. Each demo’s `fpga/top.bit` comes from its assembly listing. [Digital checks](../docs/practical/fpga-ports.json) cover both builds. We verified both demos on Dabao, the ULX3S and the discrete IC circuits.

To repeat the comparison with `yosys` and `berkeley-abc` installed:

```bash
python tests/practical/check_bio_c_sources.py "$BIO_SIM" target/release/bio2rtl
```

The [compiled-C circuit suite](../tests/spec/compiled-ic/README.md) varies source expressions, bus widths and pin assignments. It records both successful selections and counterexamples, including results on previously unused programs.

## Five original C-to-Xschem examples

The existing [I²C GPIO expander](i2c_gpio_2bit/bio_sim/main.c), [divide-by-four](clock_divider_by4/bio_sim/main.c), [75% duty divider](clock_divider_by4_75pct/bio_sim/main.c), [three-edge detector](set_after_3_rises/bio_sim/main.c) and [serial pattern detector](serial_pattern_1101/bio_sim/main.c) are the sources of their checked-in listings. The four small regression examples use inline assembly to preserve instruction encodings. Their end-to-end rebuild runs in [OpenSUSI-TR10 WSL](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript):

```bash
bash tools/setup_bio2rtl_env.sh
source .venv/bin/activate
python tools/run_bio_sim_example.py ../bio-sim --all
```

Replace `--all` with a single example name for an individual build. Use `--prepare-only` to copy those sources without building. The original mnemonic-only listings are in `tests/fixtures/python-listings`. Use `bash tools/check_historical_listings.sh` to replay them.
