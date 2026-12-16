# Offline semiconductor selection report

Open `report.html` in the generated directory. The summary identifies the input image, recovered functions, GPIO, retained state, the smallest modeled whole discrete assembly and conditional MCU products. A designer can follow a function ID into the diagram or select a block to find the corresponding table row. The discrete section keeps each bill of materials, operating conditions, numbered terminals and net list together. The MCU section groups implementations by product.

| Example | HTML | Standalone drawing | Source data |
|---|---|---|---|
| Counter with capture | [Report](../../examples/counter_capture_8bit/report/report.html) | [SVG](../../examples/counter_capture_8bit/report/architecture.svg) | [JSON](../../examples/counter_capture_8bit/report/report.json) |
| Serial-input pulse-density modulator | [Report](../../examples/serial_pdm_8bit/report/report.html) | [SVG](../../examples/serial_pdm_8bit/report/architecture.svg) | [JSON](../../examples/serial_pdm_8bit/report/report.json) |

The subsequent [deployment, GPIO and readability corrections](corrections/README.md) include the current browser views and an execution of the published commands for both demos.

## Browser comparison

The baseline is [df69735](https://github.com/doraneko94/bio2rtl/commit/df6973594569bf11c6ff3514454b6fc97ec17924). Both presentations were opened as local files in Chromium. Each directory contains nine captures per demo at 1920×1080, 1366×768, 1280×720 and 390×844. The baseline rate view shows the original frequency bands. The new rate view uses a 50,000 samples/s user assumption. The source rate in these two images is unknown. [Before](views/before) · [After](views/after)

| View at 1920×1080 | Counter | Serial PDM |
|---|---|---|
| On opening | [Before](views/before/counter-1920-opening.webp) · [After](views/after/counter-1920-opening.webp) | [Before](views/before/pdm-1920-opening.webp) · [After](views/after/pdm-1920-opening.webp) |
| Summary | [Before](views/before/counter-1920-summary.webp) · [After](views/after/counter-1920-summary.webp) | [Before](views/before/pdm-1920-summary.webp) · [After](views/after/pdm-1920-summary.webp) |
| Functional architecture | [Before](views/before/counter-1920-architecture.webp) · [After](views/after/counter-1920-architecture.webp) | [Before](views/before/pdm-1920-architecture.webp) · [After](views/after/pdm-1920-architecture.webp) |
| Discrete ICs | [Before](views/before/counter-1920-discrete.webp) · [After](views/after/counter-1920-discrete.webp) | [Before](views/before/pdm-1920-discrete.webp) · [After](views/after/pdm-1920-discrete.webp) |
| Physical wiring | [Before](views/before/counter-1920-wiring.webp) · [After](views/after/counter-1920-wiring.webp) | [Before](views/before/pdm-1920-wiring.webp) · [After](views/after/pdm-1920-wiring.webp) |
| MCU comparison | [Before](views/before/counter-1920-mcu.webp) · [After](views/after/counter-1920-mcu.webp) | [Before](views/before/pdm-1920-mcu.webp) · [After](views/after/pdm-1920-mcu.webp) |
| Requested sampling rate | [Before](views/before/counter-1920-rate.webp) · [After](views/after/counter-1920-rate.webp) | [Before](views/before/pdm-1920-rate.webp) · [After](views/after/pdm-1920-rate.webp) |
| Verification | [Before](views/before/counter-1920-verification.webp) · [After](views/after/counter-1920-verification.webp) | [Before](views/before/pdm-1920-verification.webp) · [After](views/after/pdm-1920-verification.webp) |
| Standalone SVG | [Before](views/before/counter-1920-svg.webp) · [After](views/after/counter-1920-svg.webp) | [Before](views/before/pdm-1920-svg.webp) · [After](views/after/pdm-1920-svg.webp) |

The gallery contains 14 representative reading paths, including alternate candidates, incomplete recognition, complex arithmetic, multiple cores and timed GPIO transactions. Dense drawings expose scrollable source and destination port sheets. Select **Fit** for a whole-sheet view. These images and the desktop/mobile overflow and local-link checks were produced by the browser test. [Gallery 1](gallery-1.webp) · [Gallery 2](gallery-2.webp) · [Gallery 3](gallery-3.webp) · [Gallery 4](gallery-4.webp) · [Case inventory](gallery.json)

## Drawing measurements

The orthogonal router assigns columns from signal dependencies, places terminals on an eight-unit grid, reserves block clearance and shares occupied tracks only within a net. Gates and registers have distinct input and output ports. Connected branches have dots. A grouped output bus retains individual bit-to-pad connections in the SVG descriptions and in the HTML resource and port tables. Pin drawings label every modeled terminal, including separate NC pins when the assignment supplies them.

| Measurement (before → after) | Counter | Serial PDM |
|---|---:|---:|
| Diagram nodes | 14 → 7 | 7 → 7 |
| Drawn paths | 15 → 8 | 7 → 7 |
| Interior transverse crossings | 32 → 5 | 3 → 0 |
| Collinear overlaps between distinct nets | 7 → 0 | 1 → 0 |
| Right-angle bends | 36 → 14 | 17 → 12 |
| Summed path length, SVG units | 13,211 → 1,440 | 3,788 → 1,112 |
| Bottom margin, SVG units | 470 → 26 | 771 → 26 |
| Width / height | 0.72 → 1.80 | 2.20 → 4.32 |

The final drawings have 24-unit left, right and top margins and a 26-unit bottom margin. The measurement uses the standalone viewBox and the bounds of nodes, wires and the line-style legend. Baseline margins include the old evidence appendix. The tests inspect browser text bounding boxes, node overlap, label containment, foreign tracks, unrelated node interiors and wire/label collisions. All those collision counts are zero for both final demo overviews. Crossings count segment pairs, and lengths count drawn paths including shared branches. The separate port parity test checks every original connection including each bundled output bit. [Baseline measurements](geometry-before.json) · [Revised measurements and rate test points](geometry-after.json)

## Semantic and implementation regression

| Check | Result |
|---|---|
| Rust, all targets and features | 171 passed. Formatting and Clippy with warnings denied passed. |
| Offline fixed corpus | All 44 produced HTML, JSON and SVG. All extracted logic, configuration choices, resource counts and performance estimates compared against the prior CLI. |
| Frozen functional units | 29/29 directly recognized and 29/29 finite probes matched. |
| Initialized whole-circuit proof | 37 monolithic passes and one partitioned filter pass. The filter's monolithic proof timed out. Six cases have no sampled miter. |
| MCU selection | 39/44 conditional and 40/44 conditional or design candidates. |
| TR-1um | All five core and five support-inclusive comparisons retained their reference cell counts and areas. Directed example signal checks passed. |
| Published pages | 50 full reports have identical embedded and standalone diagrams and resolvable local links. |
| Multicore | Independent two/four-core inputs, shared inputs, waits, pad conflicts and three rejection cases exercised. Baseline and current independent two-core allocations both use two SN74HC04N packages. The historical test named a superseded LVC part. |

The two main demos retain their 160/172-byte images, 18/28 state bits and three/five-package conditional whole assemblies. The counter's captured bits map to GPIO16, 17, 18, 19, 23, 24, 26 and 27 in order. In both demos the browser tests check the preferred product ceilings, the timer grid at frequency-band boundaries and adjacent integers, unit conversion, invalid/empty rates, candidate visibility, diagram selection, pan, zoom and fit. The pin drawing is compared against the serialized terminal assignments. [Validation data and all ten area comparisons](validation.json) · [Fixed-case comparison](fixed.json) · [Published diagrams and local-link inventory](publication.json)

The counter's conditions were stored as a string and omitted from the selection record by a layout-specific presence check. The selection retains the conditions whenever supplied and the renderer accepts strings and lists. The count bus uses the supplied eight-bit connection width. The counter-permutation note is emitted for grouped counter contracts. Archived report JSON keeps its original evidence, and the renderer suppresses irrelevant notes in those snapshots.

## Reproduction

Run the following in the repository root. The normal CLI has no browser or electronic design automation tool dependency.

```sh
cargo build --release --locked --bin bio2rtl --example redraw_report
cli="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
"$cli" spec examples/counter_capture_8bit/program.dis -o build/review/counter_capture_8bit/report
"$cli" spec examples/serial_pdm_8bit/program.dis -o build/review/serial_pdm_8bit/report
```

The following developer checks use the repository's proof toolchain, the separately built baseline CLI, an official bio-sim checkout and a development Python environment with Pillow and Playwright Chromium. The fixed replay deliberately removes the tool search path for the normal spec invocation.

```sh
cargo test --locked --all-targets --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
make BIO2RTL_RUST_FRONTEND="$cli" release-regression
cargo run --locked --example compare-mapped -- build/release_regression --executable-listings
python3 tests/spec/circuits/architectures.py "$cli" build/review/fixed --prove-with "$BIO2RTL_PROOF_YOSYS"
python3 tests/spec/circuits/partition.py "$BIO2RTL_PROOF_YOSYS" build/review/fixed/filter
python3 tests/spec/selection/evaluate.py build/review/fixed build/review/score.json
python3 tests/spec/report/regress.py "$BASELINE_CLI" "$cli" build/review/fixed build/review/comparison.json
python3 tests/spec/decomposition/multicore.py "$cli" build/review/multi "$BIO_SIM"
python3 tests/spec/report/check_browser.py after build/review build/review/geometry.json
python3 tests/spec/report/browser.py after --root build/review --out build/review/views
```

For publication, `python3 tests/spec/report/publish.py "$cli" "${CARGO_TARGET_DIR:-target}/release/examples/redraw_report" build/review/fixed --inventory docs/report-design/publication.json` regenerates the archived presentation files in the checkout and runs ordinary spec on both lead demos. Add `--refresh-mcu` to replay the current MCU estimates from the archived input images and host contracts. Then run `python3 tests/spec/report/gallery.py build/review docs/report-design` to regenerate the gallery. The captured baseline is needed only for the before/after comparison.

Throughput is a model estimate. An integer timer setting establishes divisibility under its clock assumptions. Electrical qualification, initialization, interrupt latency and real pin timing have their own evidence requirements. Linux Chromium exercised local navigation, zoom, candidate filtering and print CSS. Windows Edge also opened both HTML files directly from WSL UNC paths and executed the embedded navigation script. Physical printouts and live access to manufacturer sites were not tested. [Edge results](windows-edge.json) · [Counter on Windows](counter_capture_8bit-edge.png) · [Serial PDM on Windows](serial_pdm_8bit-edge.png)

To replay the Windows check from WSL with Edge installed, run the following from the repository root. It uses a temporary Edge profile.

```sh
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w "$PWD/tests/spec/report/windows.ps1")" -Root "$(wslpath -w "$PWD")"
```

The owner’s functional observations are distributed with the CLI. To replay the README C images, renamed listings, assembly variants and configuration mismatches from outside the checkout, run `python3 tests/practical/hardware_reports.py /absolute/path/to/bio2rtl`. The publication inventory also checks HTML/JSON agreement and independently renders each archived analysis. The two older deployment reports replay their board records against the archived build bytes.
