# MCU service-rate qualification

A 100 ksample/s input leaves 10 µs to acquire GPIO, update state, publish DATA and OE and service the timer. Both demos fit that budget on either RP CPU under the SRAM execution assumptions. The larger errors in the table below show why this screen alone cannot qualify hardware or eliminate an MCU. [Offline model, datasheets and clock settings](../BIO2SPEC_OFFLINE_CPU.md) · [Per-image costs, checksums and rate decisions](results.json)

## Selection at standard service clocks

Rates are whole samples per second rounded down. Each linked estimate prices a steady-state path in a real executable, including dispatch and the next poll. The AVR and STM entries use their reset clock. The archival RP estimates used 120 MHz on both devices.

| BIO | MCU | Previous | Register schedule | SRAM-slot schedule | Linked service | 100 ksample/s |
|---|---|---:|---:|---:|---:|---|
| Counter | RP2040 | 116,731 | 400,641 | 122,309 | 796,178 | Fits, 1,250 clocks available |
| Counter | RP2350A | 81,300 | 476,190 | 152,129 | 1,578,947 | Fits, 1,500 clocks available |
| Counter | AVR32DA28 | — | — | — | — | Multiport design, service timing open |
| Counter | STM32G031K8 | — | — | — | — | Multiport design, service timing open |
| Counter | ATtiny402 | — | — | — | — | 11 pads exceed six package GPIO |
| Serial PDM | RP2040 | 102,739 | 294,117 | 107,573 | 748,502 | Fits, 1,250 clocks available |
| Serial PDM | RP2350A | 71,727 | 353,773 | 132,860 | 1,470,588 | Fits, 1,500 clocks available |
| Serial PDM | AVR32DA28 | 3,014 | 5,891 | 3,233 | 6,688 | Linked service needs 598 clocks, 40 available |
| Serial PDM | STM32G031K8 | 7,568 | 37,296 | 13,651 | 74,766 | Linked service needs 214 clocks, 160 available |
| Serial PDM | ATtiny402 | — | — | — | — | Six GPIO needed. No assigned and timed whole service |

For Counter the RP2040 and RP2350A offline costs are 312 and 315 clocks, respectively. For PDM they are 425 and 424. At 120 MHz this gives Counter **384,615 / 380,952** and PDM **282,352 / 283,018** samples/s. With the default-voltage ratings of 133 / 150 MHz, the rates are **426,282 / 476,190** and **312,941 / 353,773**. The extra RP2040 200 MHz operating point requires 1.15 V and gives modeled rates of 641,025 and 470,588. The compiled RP paths at the standard clocks use **157 / 95** cycles for Counter and **167 / 102** for PDM.

At 100 ksample/s the offline service occupies 24.96% / 21.00% of the RP sample interval on Counter, and 34.00% / 28.27% on PDM. A dedicated polling core still reserves its idle time. At that same rate, 100 kHz being an integer timer setting on AVR or STM does not make the PDM update fast enough at 4 or 16 MHz. A different clock, a peripheral implementation, or faster code needs a separate evaluation.

## Origin of the earlier ranking

| Input / model | Operations | State and temporaries | Pad mapping | GPIO | Timer | Total cycles |
|---|---:|---:|---:|---:|---:|---:|
| Counter, previous M0+ | 155 | 804 | 28 | 19 | 22 | 1,028 |
| Counter, previous M33 | 176 | 1,206 | 36 | 27 | 31 | 1,476 |
| Counter, current M0+ | 169 | 96 | 20 | 9 | 18 | 312 |
| Counter, current M33 | 190 | 75 | 20 | 11 | 19 | 315 |
| PDM, previous M0+ | 202 | 904 | 21 | 19 | 22 | 1,168 |
| PDM, previous M33 | 232 | 1,356 | 27 | 27 | 31 | 1,673 |
| PDM, current M0+ | 213 | 170 | 15 | 9 | 18 | 425 |
| PDM, current M33 | 243 | 136 | 15 | 11 | 19 | 424 |

The previous schedule materialized an address and used SRAM for intermediate values. It charged three clocks per M33 load or store and two on M0+, irrespective of the successor. This accounts for 402 of 448 extra clocks on Counter and 452 of 505 on PDM. The new evaluator can retain live values and cost dependent instructions separately. The remaining differences come from the arithmetic lowering, branches, register allocation, memory reference sequences, peripheral path and clock setting. Each estimate has its own assumptions.

## Comparison with compilation

All 17 input images went through both offline executables and the current detailed mode. Thirteen have linked, eligible sampled services (38 target/image pairs). The other four are the event-driven divide-by-four, the I²C target, and the live-polling 32- and 64-bit counters. The divider has an event implementation, I²C has a per-byte CPU/peripheral design, and the two live-polling images have no one-sample worker with a defensible period. The additional sampled 64-bit accumulator does exercise multiword arithmetic on both RP cores.

The nine historical images supplied eighteen RP linked-worker disassemblies and reference ELF hashes. All nine fixed input hashes matched. Sixteen rebuilt workers have the same mnemonic sequence as the archive. The two tally workers differ. The comparison retains the archived reference identifier and the SHA-256 and independently priced service of each new ELF.

| Offline rate error relative to linked service | Median absolute | Maximum absolute | Over | Under |
|---|---:|---:|---:|---:|
| Previous schedule at same CPU clock | 85.34% | 97.21% | 1 | 37 |
| Register schedule | 48.00% | 86.24% | 4 | 34 |
| SRAM-slot schedule | 81.88% | 95.84% | 1 | 37 |

The denominator is the linked service rate at the same clock. The large filter on M33 has the largest absolute register-schedule error: 7,658 modeled clocks versus 1,054 from the linked worker and dispatcher. The largest optimistic estimate is AVR vote: 133 clocks versus 221 (+66.17% in throughput). One SRAM-slot estimate is optimistic too. These errors include compiler instruction selection, lowering and differences in timer service. They are not measurements of silicon or an error bar on a new program.

Independent instruction checks use ten hand-priced sequences from RP2350 §3.7.4.9. For example, load then dependent ADD costs three clocks, load then independent ADD costs two, and a store using the loaded register as data costs two versus three when using it as an address. SBFX followed by a dependent move costs two. A separate test distinguishes a taken conditional branch on M0+ from fall-through. Unknown control flow, unsupported timing instructions and XIP execution retain missing bounds. [Instruction tests](../../src/spec/cpu_paths.rs) · [Resource and deadline tests](../../src/spec/selection.rs)

## Required sample rate

Each cell is the **previous → current** whole-product disposition from two real CLI executions on the same machine image. C = conditional candidate, D = design requiring further verification, R = insufficient device resources, U = undetermined. The timing contract in this test supplies the requested rate; it does not establish that the source BIO retires within that period. The JSON records CPU fit and exact timer divider/count independently, including neighboring integer rates at each ceiling. A CPU budget can fit even when the timer cannot represent the period.

### Counter

| Required samples/s | ATtiny402 | AVR32DA28 | STM32G031K8 | RP2040 | RP2350A |
|---:|---|---|---|---|---|
| 10,000 | R → R | D → D | D → D | C → C | C → C |
| 50,000 | R → R | D → D | D → D | C → C | C → C |
| 80,000 | R → R | D → D | D → D | C → U | C → C |
| 100,000 | R → R | D → D | D → D | C → C | U → C |
| 100,003 | R → R | D → D | D → D | U → U | U → U |
| 120,000 | R → R | D → D | D → D | U → U | U → C |
| 150,000 | R → R | D → D | D → D | U → U | U → C |
| 200,000 | R → R | D → D | D → D | U → C | U → C |
| 500,000 | R → R | D → D | D → D | U → D | U → D |
| 1,000,000 | R → R | D → D | D → D | U → D | U → D |
| 200,000,000 | R → R | D → D | D → D | U → U | U → U |

### Serial PDM

| Required samples/s | ATtiny402 | AVR32DA28 | STM32G031K8 | RP2040 | RP2350A |
|---:|---|---|---|---|---|
| 10,000 | U → U | D → D | D → C | C → C | C → C |
| 50,000 | U → U | D → D | D → D | C → C | C → C |
| 80,000 | U → U | D → D | D → D | C → U | U → C |
| 100,000 | U → U | D → D | D → D | C → C | U → C |
| 100,003 | U → U | U → D | U → D | U → U | U → U |
| 120,000 | U → U | U → D | U → D | U → U | U → C |
| 150,000 | U → U | U → D | U → D | U → U | U → C |
| 200,000 | U → U | D → D | D → D | U → C | U → C |
| 500,000 | U → U | D → D | D → D | U → D | U → D |
| 1,000,000 | U → U | D → D | D → D | U → D | U → D |
| 200,000,000 | U → U | U → U | U → U | U → U | U → U |

At 100,003 samples/s the RP CPU budgets fit, but neither standard clock has an integer timer setting. At 200,000,000 samples/s there is less than a single core clock per sample at either standard service clock. Those two rows are negative controls. For the counter at 120 ksample/s, check both the duty budget and the integer grid: 125 MHz does not divide exactly by 120 kHz. No physical pulse capture, board clock accuracy or startup qualification is implied.

## Regression results

All 176 Rust tests, formatting and Clippy with warnings denied passed. The 44 fixed inputs reproduced their circuit semantics, architecture SVG, specialist selection and discrete configurations against the baseline. Functional recognition and finite probes each scored 29/29. Thirty-seven monolithic initialized proofs passed, the filter passed its partitioned proof, and six inputs still have no sampled miter. The five TR-1um cores and five support-inclusive comparisons retained their cell counts and areas. Stock APB simulation matched DATA/OE on the 574 counter and 286 PDM observations at 50 kHz. The full PDM run matched all 65,536 TICK bits over 256 settings at its 20 kHz test timebase. Hardware remains NOT_TESTED.

All 50 public HTML reports passed the 850 local-link checks. Chromium tested 1920, 1366, 1280 and 390 px, including 33 counter and 79 PDM rate values and invalid/empty fields. The separate archived nine-input check exercised 168 exact-rate comparisons at the original linked clocks. The register schedule made three optimistic and three pessimistic admissions relative to those archived settings.

## Reproduction

Build the baseline executable from `05f455abd19ca0c42f5294b55595e08a3ff02f5a` in another checkout. Set `BASELINE_CLI` to its absolute path. The optional validation requires the Pico SDK 2.2.0, Arm GCC 10.3.1, AVR tools/device packs, STM headers, CMake, Ninja and picotool. Set `PICO_SDK_PATH`, `CMAKE_PREFIX_PATH` and `PATH` for that installation. `PACKS` is the pack root accepted by `--port-packs`. `WIDE` is the output of the existing wide-firmware regression containing count32/program.dis and count64/program.dis. Use a fresh output directory. [Toolchain setup](../BIO2SPEC_PRODUCTION.md) · [Wide firmware fixture](../../tests/wide/check.sh)

```sh
cargo build --release --locked --bin bio2rtl --example redraw_report
cli="$PWD/target/release/bio2rtl"
python3 tests/spec/circuits/architectures.py "$cli" build/rates/fixed --prove-with "$BIO2RTL_PROOF_YOSYS"
python3 tests/spec/circuits/partition.py "$BIO2RTL_PROOF_YOSYS" build/rates/fixed/filter
python3 tests/spec/selection/evaluate.py build/rates/fixed build/rates/score.json
python3 tests/spec/report/regress.py "$BASELINE_CLI" "$cli" build/rates/fixed build/rates/circuit-comparison.json --mcu-revision
python3 tests/spec/production/service_rates.py "$BASELINE_CLI" "$cli" build/rates/fixed "$WIDE" "$PACKS" build/rates/services build/rates/results.json
python3 tests/spec/report/publish.py "$cli" target/release/examples/redraw_report build/rates/fixed --refresh-mcu --inventory build/rates/links.json
python3 tests/spec/report/check_browser.py after examples build/rates/browser.json
```

The directory for each linked service contains its disassembly, ELF and compiler logs. All 50 published reports were regenerated. Archived reports keep the original historical allocation and circuit evidence; their current MCU records and self-contained configuration indices live under `mcu_reassessment`. Both live demo JSON reports use the standard top-level allocation. [Local-link checks](../report-design/publication.json) · [Browser checks](browser.json)
