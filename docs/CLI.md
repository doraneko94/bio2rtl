# CLI reference

[English setup](SETUP_en.md) · [日本語の環境構築ガイド](SETUP.md)

Run the CLI examples in **Bash in WSL** or on native Linux. [Install the CLI](SETUP_en.md#install-cli) to use the bare `bio2rtl` command outside the checkout. The README installs the CLI in WSL and works in the bio-sim module directory.

| Task | Recommended environment |
|---|---|
| Compile the tool with `cargo build`, run `init`, `check`, `spec` or generate RTL with `deploy` | [Standard Ubuntu on WSL](SETUP_en.md#ubuntu) |
| Run `bio2rtl build`, generate a benchmark or open the resulting `.sch` in Xschem | [ISHI-kai OpenSUSI-TR10 on WSL](SETUP_en.md#ishi) |
| Synthesize or route an FPGA design | [WSL with the FPGA tools](SETUP_en.md#tools) |
| Program Dabao | [Windows PowerShell](SETUP_en.md#windows) with `bio-loader` |
| Program the ULX3S | [OSS CAD Suite Command Prompt](SETUP_en.md#programmer) with `openFPGALoader` |
| Run `bio reload`, `bio clear` and `test` commands | Tera Term on Windows, connected to Dabao’s COM port after bio-loader exits |

## Counter from C on the ULX3S

From the directory containing the bio-sim output, run `bio2rtl deploy counter.dis --firmware counter.bin` for an externally enabled sample core. Add `-c /path/to/examples/counter_capture_8bit/project.toml` to generate the complete FPGA circuit. Use the corresponding serial PDM project with `serial_pdm.dis`. Only `core.sv` goes to Yosys; the board LPF supplies the physical constraints to nextpnr. The same config can be passed to `bio2rtl build` for TR-1um. [Build commands](REBUILD.md#bitstream) · [Target wiring](practical/replacement-demo.md)

## Commands for the bundled assembly listings

Run these examples from the root of the bio2rtl checkout in WSL Bash. The listings under `examples/` come from assembly and have different bytes from the C builds in the README. These examples assume an [installed CLI](SETUP_en.md#install-cli). To use a local build, follow the [two-demo guide](REBUILD.md#build-cli).

| Goal | Command or procedure | What to inspect |
|---|---|---|
| Compare ICs and MCUs | `bio2rtl spec examples/counter_capture_8bit/counter.dis` | Open `build/counter/spec/report.html`. The same directory contains `architecture.svg` and `report.json`. |
| Generate the complete counter for ULX3S | `bio2rtl deploy examples/counter_capture_8bit/counter.dis -c examples/counter_capture_8bit/project.toml` | `build/counter/deploy/core.sv` includes the input synchronizers, sample strobe and external ports. |
| Generate a TR-1um design or prove timing | [Rebuild steps 1 and 2](REBUILD.md#rebuild) | `bio2rtl build` produces the mapped design. Snapped timing uses `--timing-evidence`. The [clocked GPIO profiles](#portable-fpga-cores-with-an-explicit-official-gpio-timing-contract) build their official reference during deployment. |
| Build the ULX3S bitstream | [Rebuild step 3](REBUILD.md#bitstream) | Both designs use the generated sample-equivalent top and their own LPF. |

Choose a new or empty deployment directory. Both demos select 50 kHz sample-equivalent operation with `-c project.toml`. Select `-c timing.toml` and supply the independent proof evidence to reproduce the original timing contracts. Without an explicit project, both commands discover `bio2rtl.toml` beside the listing, then in the working directory. With neither file, supported Quantum transfers use an externally enabled sample core. Outputs default to `build/<listing-stem>/spec` and `build/<listing-stem>/deploy`. Use `-o NEW_DIRECTORY` to keep another run.

### Event-driven projects

For supported event-driven designs, `bio2rtl deploy INPUT.dis -c PROJECT.toml -o NEW_DIRECTORY` also runs the TR-1um flow and produces a device comparison. Use `--board ulx3s-85 --run-tools` with a supported board configuration. This workflow checks edge sequences or I²C address responses. Supply external requirements with `--requirements FILE.json` and an optional device catalog with `--device-db FILE.json`. Each `candidates[].comparisons` entry in its `report.json` records the demand, device capability, units, rule, result and sources. The [standalone component report](#standalone-component-allocation) has its own schema and needs only a listing.

## TR-1um environment

`bio2rtl build` generates a dedicated circuit. The ISHI-kai image is recommended because Xschem can use the [TR-1um cell libraries](SETUP_en.md#pdk) in the same environment. Neither `check` nor `build` alone requires an external PDK. If you have the ISHI-kai distribution, you can run the other CLI commands there too.

## `bio2rtl init`

**WSL Bash.** Create a minimal project from known pins.

```bash
bio2rtl init PROGRAM.dis \
  --io PIN_A=16 \
  --io PIN_B=GPIO17 \
  --clock PIN_A \
  --name project_name
```

`--io` accepts both `NAME=16` and `NAME=GPIO16`.

Use `--core-only` to omit TR-1um POR/I/O/full-chip support. The generated core is still mapped to TR-1um standard cells.

## `bio2rtl check`

**WSL Bash.** Run this from your project directory.

```bash
bio2rtl check PROGRAM.dis
```

Validates the TOML without compiling. Unknown/obsolete options are rejected rather than ignored.

## `bio2rtl build`

**WSL Bash (ISHI-kai recommended).** Use the same distribution for generation and schematic inspection.

```bash
bio2rtl build PROGRAM.dis
```

The shorter form runs the same build.

```bash
bio2rtl PROGRAM.dis
```

To keep intermediate results for a later run, specify the work directory and enable reuse.

```bash
bio2rtl build PROGRAM.dis \
  --build-dir build \
  --work-dir .bio2rtl-work \
  --reuse-work
```

`--reuse-work` is useful after an external timeout because completed semantic checkpoints can be reused.

## `bio2rtl benchmark`

**WSL Bash (ISHI-kai recommended).** Run after a full-chip I²C build.

```bash
bio2rtl benchmark PROGRAM.dis
```

Ver.1 currently provides the directed benchmark fixture for the bundled `i2c_gpio_2bit` project. It generates an Xschem schematic with PWL-driven SCL and PWL-driven master SDA open-drain control.

## Standalone component allocation

**WSL Bash (standard Ubuntu is sufficient).** Run `bio2rtl spec counter.dis` from the directory containing the linked listing. Open `build/counter/spec/report.html` in your Windows browser or read `build/counter/spec/report.json`. [How to read the demo reports](REBUILD.md#report) · [Implementation and validation](BIO2SPEC_ALLOCATION.md)

For a bio-sim listing ending in `__bio_postlink_code_end` and an omitted zero-data run (`...`), keep the matching linked `.bin` next to the `.dis`, with the same stem. For example, run `bio2rtl spec test-ws2812.dis` with `test-ws2812.bin` present. The report inventories the validated instructions, linked data size and unresolved behavior. For autonomous sources such as `blink.dis`, pulse durations reported in retired instructions require a separate clock-level evaluation to obtain seconds.

The standard selection command runs offline even when SDK environment variables are set. Cross-compilation is opt-in: use `--cpu-paths` for object instruction paths, `--pico-service` for a linked Pico/Pico 2 service, or `--port-packs DIR` for the supported STM32/AVR service. These developer checks share the same BIO semantics, model templates, allocator and pricing as the standard command. Use `--bench-result FILE` to import an identified finite measurement. [Selection examples and reproduction](chip-selection/README.md)

### Portable FPGA cores with an explicit official GPIO timing contract

A polling inverter and a free-running GPIO source have no external sample-enable
boundary. The `deploy` command accepts their detailed clock contracts and
checks the emitted portable SV against the pinned official BIO half-clock
model. The examples below use the compiled stock bio-sim listings. From the
bio2rtl root, point `BIO_SIM` at the pinned checkout used in the
[compiler qualification instructions](../tests/spec/compiled-ic/README.md).
Use a new output directory per deployment.

```sh
bash tools/bio_reference/build_state_bridge.sh "$BIO_SIM" build/official-state
export BIO2RTL_STATE_BRIDGE="$PWD/build/official-state/bio-state-bridge"
bio2rtl deploy tests/fixtures/stock-bio/blink.dis -c tests/timing/portable_gpio/clock.toml -o build/clocked-blink
bio2rtl deploy "$BIO_SIM/sw/invert/invert.dis" -c tests/timing/portable_gpio/invert.toml -o build/clocked-invert
```

Compile the stock invert C example in bio-sim first (`cd sw`, then
`python -m ziglang build -Dmodule=invert`). These two deployments use Yosys
(`--formal-yosys PATH`) and Verilator (`VERILATOR=/absolute/path`).
Each produces `core.sv`, `program.bin`, `report.json` and the proved TR-1um
netlist and Xschem schematic under `tr1um/`. Run `bio2rtl build INPUT.dis
-c CONFIG --build-dir OUT` for the ASIC alone. The ordinary sampled deployment
continues to accept a listing with no project file.

The pulse example specifies immediate GPIO publication, a 25 MHz reference
clock and the required high/low widths. Omitting `quantum_divider_raw` in
this autonomous profile requires a machine-proved closed instruction loop.
The inverter example specifies a 1 MHz clock, a fixed cold-boot host sequence,
GPIO synchronization and later idle host. It preserves the polling and startup
delay visible at the pads. These reference clocks are external assumptions.
See the [measured coverage and limitations](compiled-ic/backends.md).
