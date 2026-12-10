# CLI reference

## FPGA and bio2spec output

Use `bio2rtl deploy INPUT.dis -o NEW_DIRECTORY` to generate portable SystemVerilog, the TR-1um implementation and the bio2spec report. Use `--board ulx3s-85 --run-tools` to build an ECP5 bitstream. The experimental chip screen extracts edge sequences or observes I²C address responses in the machine-derived event model. Uncharacterized behavior and unverified MCU ports remain undecided. Supply optional external limits (bus rate, latency, voltage, pin count or pad constraints) with `--requirements FILE.json` and a device catalog with `--device-db FILE.json`. Each entry in `report.json` under `candidates[].comparisons` gives the criterion, demand or measured usage, device value, units, rule, result and sources. [Worked chip comparisons](../README.md#demo-bio2spec) · [ULX3S build and wiring](../README.md#demo-fpga)

## TR-1um environment

For the TR-1um demo and physical follow-up, use the ISHI-kai OpenSUSI-TR10 WSL image. See [`SETUP.md`](SETUP.md). `bio2rtl check/build` itself does not require a local PDK checkout.

## `bio2rtl init`

Minimal project setup from user-known pins only:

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

```bash
bio2rtl check PROGRAM.dis
```

Validates the TOML without compiling. Unknown/obsolete options are rejected rather than ignored.

## `bio2rtl build`

```bash
bio2rtl build PROGRAM.dis
```

Equivalent shorthand:

```bash
bio2rtl PROGRAM.dis
```

Useful reproducibility options:

```bash
bio2rtl build PROGRAM.dis \
  --build-dir build \
  --work-dir .bio2rtl-work \
  --reuse-work
```

`--reuse-work` is useful after an external timeout because completed semantic checkpoints can be reused.

## `bio2rtl benchmark`

After a full-chip I2C build:

```bash
bio2rtl benchmark PROGRAM.dis
```

Ver.1 currently provides the directed benchmark fixture for the bundled `i2c_gpio_2bit` project. It generates an Xschem schematic with PWL-driven SCL and PWL-driven master SDA open-drain control.

## Standalone component allocation

Run `bio2rtl spec program.dis -o build/spec` in the resource-allocation development checkout. The executable listing is the only required input. Open `report.html` or read the equivalent JSON. [Implementation and validation](BIO2SPEC_ALLOCATION.md)

The standard selection command runs offline even when SDK environment variables are set. Cross-compilation is opt-in: use `--cpu-paths` for object instruction paths, `--pico-service` for a linked Pico/Pico 2 service, or `--port-packs DIR` for the supported STM32/AVR service. These developer checks share the same BIO semantics, model templates, allocator and pricing as the standard command. Use `--bench-result FILE` to import an identified finite measurement. [Selection examples and reproduction](chip-selection/README.md)
