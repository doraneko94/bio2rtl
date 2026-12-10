# BIO chip selection examples

Each example contains the executable BIO disassembly, a GitHub-readable selection table, the complete HTML and JSON reports and the implementation models linked from the HTML. The four detailed reports include performance estimates from compiling that specific BIO on a developer machine. For offline selection using only the Rust executable, run the command below from the repository root. The meter also uses the existing host timing configuration beside its listing.

| BIO input | Selection question | Results |
|---|---|---|
| Variable-duty PWM | Which MCU can meet the requested sample rate at the lowest comparable BOM cost? | [Report and input](pwm/README.md) |
| Pulse-width meter | What margin do the linked CPU models have at the configured sample period? | [Report and input](meter/README.md) |
| Six-bit conditional hold | How do a sampled CPU, PWM-strobed PIO and buffered discrete logic compare? | [Report and input](hold6/README.md) |
| Periodic output and two independent counters | Which discrete packages and MCU resources can run the three functions concurrently? | [Report and input](parallel/README.md) |

```sh
cargo build --release --locked --bin bio2rtl
target/release/bio2rtl spec docs/chip-selection/meter/meter.dis -o build/meter
```

Open `build/meter/report.html`. Models that fit the detected behavior still have separate startup, pin timing and electrical qualifications. The frequency table screens the modeled capacities; a specific request must also satisfy its timer or oscillator setting. The quotes use USD, 100 pieces of each SKU and regulated 3.3 V. Incomplete quotes do not compete for lowest BOM price. The reports retain local artifact names and hashes to identify the analyzed images.

For optional developer reproduction, link the same input with `--pico-service --port-packs DIR` after installing the corresponding toolchains. The qualification procedure runs the nine inputs and checks clock settings, BOMs and the 36 compiler-free regressions. Export the four examples with `python3 tests/spec/production/publish_reports.py REPORTS INPUTS docs/chip-selection`. The exporter consumes the existing report data and copies text models only. [Toolchain and qualification procedure](../BIO2SPEC_PRODUCTION.md) · [Nine-input measurements](../baseline/bio2spec-selection.json) · [Timing and prices](../BIO2SPEC_SELECTION.md)

[Implementation files](SOURCES.md) · [Public snapshot verification](verification.json)
