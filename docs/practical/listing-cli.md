# Listing-only deployment and timed deployment

A bare `bio2rtl deploy counter.dis` accepts a supported Quantum transfer at an externally supplied sample boundary. The portable module takes `clk`, `restart`, `sample_enable` and `sampled_gpio` and drives `pad_data` and `pad_oe`. The report records the decoded state updates and GPIO masks. The caller chooses the interval between strobes. The clock frequency and divider are unknown in this run.

The comparison baseline is [3a13889](https://github.com/doraneko94/bio2rtl/commit/3a138897fa1f2b7377379d94c8384ed607dfedec). Both demo programs used their original machine images. Each named quick-start listing also reproduces the demo’s original `program.bin`.

| Measured result | Counter with capture | Serial-input PDM |
|---|---:|---:|
| GPIO inputs | 1, 2, 3 | 1, 2, 3, 11, 12 |
| GPIO outputs | 16–19, 23, 24, 26, 27 | 16 |
| Short-form timed project at 25 MHz | 1,250 clocks (50 µs) | 512 clocks (20.48 µs) |
| Timed L1 / L2 / L3 / L4 | PASS / PASS / PASS / UNKNOWN | PASS / PASS / PASS / UNKNOWN |
| Timed TR-1um core cells | 318 | 333 |
| Timed core area (µm²) | 1,309,548.18 | 1,318,280.88 |
| Official APB, 50 kHz loader profile, settled DATA and OE | 574 / 574 | 286 / 286 |
| Numbered IC model vs. generated RTL | 3 packages, 574 observations including the board wrapper | 5 packages, 65,536 TICKs for each of two implementations |

Each of the following RTL files matched its baseline byte for byte, including its DATA and OE logic. In that earlier comparison, the counter board used the sample core and the serial PDM board used the timed core. The [current hardware demos](replacement-demo.md) both use the 50 kHz sample-equivalent configuration. The baseline for the PDM sample comparison used the original project with `mode = "sample-equivalent"` and the timed-only `sampled_divider_restart` field removed.

| RTL | SHA-256 |
|---|---|
| Counter, external sample enable | `c564036468432d1bacc6b28d1b65f5041b16d69d456f9d7816fb84b5cfb93b7b` |
| Counter, timed | `b29f755500e5ec0da1609040643d480732474d96943bcb3fe4a959c259f3e6cd` |
| Serial PDM, external sample enable | `cd431214aac34145de2ea3748174fc4314b4d4caf7eb102ee31178fd79241e87` |
| Serial PDM, timed | `a25d5c6622af791a62f204ece05ce5b20669aa5e1aa85991731d505aa00baec8` |

## Reproduce from the checkout

The listing-only acceptance test creates temporary projects, verifies both filenames and their aliases, and compares output masks and image bytes. It exercises partial pin names, automatic and explicit configuration, detailed TOML, the board and shared clock checks, a live-polling rejection, dynamic OE and output collisions.

```bash
cargo build --release --locked --bin bio2rtl
export BIO2RTL="$(realpath target/release/bio2rtl)"
python3 tests/practical/project_cli.py "$BIO2RTL"
```

For the following tests, install the [developer tools](../SETUP_en.md#tools) and set `BIO_SIM` to the pinned [official simulator checkout](../REBUILD.md#sim). The proof commands require native Yosys/ABC, Verilator, Make and a C++ compiler. Each command below reads the Bash blocks from the generated HTML, runs them in new output directories, and checks the resulting mapped area, RTL digest and proof levels against the published demo evidence.

```bash
mkdir -p build
RUN=$(mktemp -d "$PWD/build/listing-check.XXXXXX")
python3 tests/spec/report/deploy_examples.py counter_capture_8bit "$RUN"
python3 tests/spec/report/deploy_examples.py serial_pdm_8bit "$RUN"
```

Both proof runs start with fresh CPU projection, instruction-retirement, Quantum and GPIO evidence. Using the PDM’s evidence to deploy the counter was rejected at the CPU/firmware/transfer check. Arbitrary power-on behavior remains unproved. The 50 kHz APB replay above uses a separate host configuration (25 MHz, divider 500).

The fixed-corpus comparison ran both CLIs with an empty executable search path. The 44 JSON reports and 44 architecture SVGs were byte-identical. All 29 frozen functions were recognized. The initialized score remains 38/44, including the large filter’s partitioned proof. Its monolithic proof times out. All ten TR-1um core and support comparisons for the five existing circuits matched the baseline cell counts and areas. Publication checked 50 complete reports and 850 local links. [Corpus and area reproduction](../report-design/README.md#reproduction) · [Baseline comparison tool](../../tests/spec/report/regress.py)
