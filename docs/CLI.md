# CLI reference

[English setup](SETUP_en.md) · [日本語の環境構築ガイド](SETUP.md)

Run the CLI examples in **Bash in WSL** or on native Linux. [Install the CLI](SETUP_en.md#install-cli) to use the bare `bio2rtl` command outside the checkout. The README uses `"$BIO2RTL"` to call a locally built copy.

| Task | Recommended environment |
|---|---|
| Compile the tool with `cargo build`, run `init`, `check`, `spec` or generate RTL with `deploy` | [Standard Ubuntu on WSL](SETUP_en.md#ubuntu) |
| Run `bio2rtl build`, generate a benchmark or open the resulting `.sch` in Xschem | [ISHI-kai OpenSUSI-TR10 on WSL](SETUP_en.md#ishi) |
| Synthesize or route an FPGA design | [WSL with the FPGA tools](SETUP_en.md#tools) |
| Program a board or start a serial session | [Windows PowerShell](SETUP_en.md#windows) with `bio-loader` for Dabao or `openFPGALoader` for ULX3S |

## FPGA and bio2spec output

Use `bio2rtl deploy INPUT.dis -o NEW_DIRECTORY` to generate portable SystemVerilog, the TR-1um implementation and the bio2spec report. Use `--board ulx3s-85 --run-tools` to build an ECP5 bitstream. The experimental chip screen extracts edge sequences or observes I²C address responses in the machine-derived event model. Uncharacterized behavior and unverified MCU ports remain undecided. Supply optional external limits (bus rate, latency, voltage, pin count or pad constraints) with `--requirements FILE.json` and a device catalog with `--device-db FILE.json`. Each entry in `report.json` under `candidates[].comparisons` gives the criterion, demand or measured usage, device value, units, rule, result and sources. [Worked chip comparisons](../README.md#demo-bio2spec) · [ULX3S build and wiring](../README.md#demo-fpga)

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

**WSL Bash (standard Ubuntu is sufficient).** Run `bio2rtl spec program.dis -o build/spec` in the resource-allocation development checkout. The executable listing is the only required input. Open `build/spec/report.html` in your Windows browser or read the equivalent JSON. [Implementation and validation](BIO2SPEC_ALLOCATION.md)

The standard selection command runs offline even when SDK environment variables are set. Cross-compilation is opt-in: use `--cpu-paths` for object instruction paths, `--pico-service` for a linked Pico/Pico 2 service, or `--port-packs DIR` for the supported STM32/AVR service. These developer checks share the same BIO semantics, model templates, allocator and pricing as the standard command. Use `--bench-result FILE` to import an identified finite measurement. [Selection examples and reproduction](chip-selection/README.md)
