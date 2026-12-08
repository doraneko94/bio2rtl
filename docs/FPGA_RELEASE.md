# bio2rtl — Prototype on Baochip, Deploy Anywhere

bio2rtl translates the instruction bytes in a Baochip BIO disassembly and the adjacent project TOML into a dedicated circuit. The Rust compiler checks the listing against the decoded instructions, extracts GPIO operations, event conditions, state and update expressions, and lowers them to logic and storage. The portable SystemVerilog and TR-1um mapping reuse this analysis. The FPGA wrapper supplies pad enables, reset and board clocks. The divider uses the external rising edge. The expander samples external lines using the board oscillator and drives SDA low or releases it. The circuit contains no BIO processor or instruction memory.

Both designs passed synthesis, placement, routing and bitstream generation on the ULX3S (Lattice ECP5 LFE5U-85F-6BG381C). The generated core is synthesizable SystemVerilog independent of the FPGA vendor and ASIC process. Porting it to another FPGA requires a wrapper, pin assignments, clock constraints, I/O buffers and electrical settings for that board, followed by a build and verification with its toolchain. The AMD parts in the catalog are selection candidates.

[Reproduce both designs](FPGA_REPRODUCTION.md) · [日本語](FPGA_RELEASE_ja.md)

## Requirements and candidate selection

In the offline HTML, open the complete JSON to inspect pad directions, enables, register widths, dependencies, operations, event detectors, clock requirements, proof assumptions and measured resource usage. The TR-1um core includes only the mapped cells. The report gives support-inclusive totals separately. FPGA counts are specific to the tool and target. Unproved resource lower bounds, physical limits and unknown measurements are null. Product bus rate, allowable latency, I/O supply and protocol expectations come from a separate requirements file. A BIO polling interval alone does not determine the product's speed requirement.

For each candidate, bio2spec reports the design or product value alongside the device value, units, rule, outcome and sources in `candidates[].comparisons`. The FPGA rows use the resource and internal clock data from that design’s place-and-route run. [Worked comparisons](../README.md#how-bio2spec-selects-chip-candidates)

The 11 entries in the sourced device catalog are evaluated deterministically. The `interface_fit` classes mean A (the digital interface is available as specified), B (changes or implementation work needed), C (a documented conflict), and D (information missing). `status` is the separate decision against the entire product contract. Inspect `conflicts`, `unverified`, `reason` and `implementation_stage`. For example, the discrete counter needs edge/phase adaptation and a commercial expander may need address, register and reset changes. MCU/PIO candidates require software and timing qualification. TR-1um is a fabrication option. Cell area does not determine die area or price. [Catalog and requirements](../technology/deployment)

## Interpreting evidence

| Evidence | Scope |
|---|---|
| Decoding and mapping | Validated listing bytes, selected project, generated TR-1um logic and its recorded checks |
| Divider portable RTL | Inductive logical proof of the reset/edge/output-enable contract. The archived BIO checkpoint proof has additional assumptions: initially Low, one 1 MHz core, fixed two-stage synchronizer, no further host traffic. The 128 µs steady-state result requires the recorded dwell. Startup FAIL and the incomplete justification of the full RTL state projection remain documented. |
| I²C | Finite board-wrapper simulations cover transactions, timing variation and pad release. Arbitrary-length equivalence to official BIO remains unproved. |
| FPGA implementation | Synthesis, routing, register timing and packing are separate results. Formal equivalence after routing is unproved. Board limits, including minimum external pulse width, require separate qualification. |
| Board observations | The operator confirmed the ULX3S divider with Dabao. Frequency, duty, reset/stop/resume, waveform, tested board revision and exact flashed hash were not supplied. The I²C board test is NOT_TESTED. |
| Other implementation limits | Wide-program L4 remains UNKNOWN. Some BIO instructions, including the outstanding C stack-store proof, remain unsupported at the requested proof level. MCU code generation, ASIC fabrication and silicon measurements are outside this submission. |

`bio2rtl-hardware-v1` stores the reference design, board/target, four digests, reference commit, optional observed part/revision and flashed identity, source, numeric measurements, instrument, waveform and individual checks. Supply an actual flashed SHA-256 to bind a result to specific bytes. A functional report with unknown flashed identity is shown as such. Future bench results can be attached without rebuilding. [Observation records](../tests/deploy/hardware)

## Release evidence

The dated changes are in the changelog. The source-only export uses a committed tree, excluding historical machine-specific logs and external executables. The developer history retains original evidence and counterexamples. Use the release source archive for redistribution. [Technical history](../CHANGELOG.md) · [Divider report](release-candidate/divider/report.html) · [I²C report](release-candidate/i2c/report.html)
