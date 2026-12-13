# Report corrections for deployment and pin selection

The baseline is [902ea87](https://github.com/doraneko94/bio2rtl/commit/902ea87ef8e3690f68017bc60978ca3aff9127da). The two demo reports were generated from their disassemblies. The other 48 full public reports retain their archived JSON evidence. [Counter report](../../../examples/counter_capture_8bit/report/report.html) · [Serial PDM report](../../../examples/serial_pdm_8bit/report/report.html) · [Machine-readable results](results.json)

| Check | Baseline observation | Revised result |
|---|---|---|
| FPGA / ASIC commands | The displayed deploy command exited with `UNSUPPORTED` for both projects. Their timing-equivalent configurations require independent evidence. | The counter's sample core uses its separate board configuration. The PDM board uses the timed core. The timed recipe builds the TR-1um model, proves the official CPU projection, prepares the per-image retirement and peripheral evidence, then invokes deploy with that evidence and a formal Yosys executable. |
| MCU pin map | Both RP products had populated GPIO maps in JSON and no corresponding rows in their HTML implementation details. | The counter has 11 rows per RP product and PDM has six. The MCU GPIO index and the optional Pico board GP index are independent assignments. The physical package pin is Unknown when absent. The six AVR32DA28 and six STM32G031K8 PDM rows retain their port names and physical pins. Every assigned attempt was compared with JSON. |
| Function inputs | The PDM input cell included GPIO12 twice and embedded the clear condition in the input list. It traversed diagram stages shared by the report. | Each row draws on its incoming feature connections and its own transfer evidence. The five PDM pins carry their recovered roles. Edge and clear conditions have their own column. The counter and capture rows use their respective event pins and share the clear input. |
| Units | The 120,000,000 Hz clock occupied three lines at 390 px and two at 1280 px. | The same value is 120 MHz on one line at all four widths. Clocks keep exact precision. The mobile MCU table scrolls horizontally. |
| Unresolved behavior | The READMEs referred to a heading absent from both demos. | Both language guides point to **Verification and limitations → Unresolved behavior**. The browser compared the list with JSON in all 35 reports containing residuals and checked the empty-state text in the other 15. |

## Browser evidence

Chromium opened local files. The sample-rate filter, diagram geometry and operations were also exercised by the existing browser regression. [Before measurements](before/checks.json) · [After measurements](after/checks.json)

| Screen width | Counter MCU comparison | Serial PDM MCU comparison |
|---|---|---|
| 390 px | [Before](before/counter-390-mcu.webp) · [After](after/counter-390-mcu.webp) | [Before](before/pdm-390-mcu.webp) · [After](after/pdm-390-mcu.webp) |
| 1280 px | [Before](before/counter-1280-mcu.webp) · [After](after/counter-1280-mcu.webp) | [Before](before/pdm-1280-mcu.webp) · [After](after/pdm-1280-mcu.webp) |
| 1366 px | [Before](before/counter-1366-mcu.webp) · [After](after/counter-1366-mcu.webp) | [Before](before/pdm-1366-mcu.webp) · [After](after/pdm-1366-mcu.webp) |
| 1920 px | [Before](before/counter-1920-mcu.webp) · [After](after/counter-1920-mcu.webp) | [Before](before/pdm-1920-mcu.webp) · [After](after/pdm-1920-mcu.webp) |

| Reading task at 1366 px | Counter | Serial PDM |
|---|---|---|
| Generate RTL | [Before](before/counter-1366-commands.webp) · [After](after/counter-1366-commands.webp) | [Before](before/pdm-1366-commands.webp) · [After](after/pdm-1366-commands.webp) |
| Find RP2040 pins | [Before](before/counter-1366-pins.webp) · [After](after/counter-1366-pins.webp) | [Before](before/pdm-1366-pins.webp) · [After](after/pdm-1366-pins.webp) |
| Inspect feature inputs and triggers | [Before](before/counter-1366-functions.webp) · [After](after/counter-1366-functions.webp) | [Before](before/pdm-1366-functions.webp) · [After](after/pdm-1366-functions.webp) |
| Read the verification scope | [Before](before/counter-1366-verification.webp) · [After](after/counter-1366-verification.webp) | [Before](before/pdm-1366-verification.webp) · [After](after/pdm-1366-verification.webp) |

## Independent command replay

Each demo's Bash blocks were extracted from a newly generated report and executed in order in a new output directory. The official bio-sim revision was `7e9c9615e1c900c7ddae1c4645a87078b217abc3`. Both board cores reproduced the checked-in RTL byte for byte. The following settings come from the demo project files.

| Demo | Reference clock | Divider (ACLK) | Timing proof | TR-1um cells | Area (µm²) |
|---|---:|---:|---|---:|---:|
| Counter with capture | 25 MHz | 1,250 | L1–L3 PASS, L4 UNKNOWN | 318 | 1,309,548.18 |
| Serial-input PDM | 25 MHz | 512 | L1–L3 PASS, L4 UNKNOWN | 333 | 1,318,280.88 |

The original 44 fixed inputs produced byte-identical JSON and SVG compared with a separate build of the baseline CLI. There were 37 monolithic initialized proof passes, one filter timeout followed by 51 successful partition obligations and publication, and six inputs with no sampled miter. All 29 functional units were recognized. All 174 Rust tests passed, as did formatting, Clippy, and all ten TR-1um area and cell-count comparisons. All 50 published JSON files and standalone drawings were byte-identical to the baseline. The HTML embedded the same drawings and all 850 local links resolved. Physical device validation remains **NOT_TESTED**.

From the repository root, with the [development toolchain](../../SETUP_en.md) installed, set `BIO2RTL` to the built release executable, `BIO_SIM` to the official checkout and put native Yosys with ABC on PATH. The following commands replay the guide and browser checks. The browser checks require the development Playwright/Chromium and Pillow environment.

```bash
python3 tests/spec/report/deploy_examples.py counter_capture_8bit build/guide-check
python3 tests/spec/report/deploy_examples.py serial_pdm_8bit build/guide-check
python3 tests/spec/report/corrections.py after --out build/guide-check/browser
python3 tests/spec/report/check_browser.py after examples build/guide-check/geometry.json
```

For the fixed corpus, use the [fixed replay and partition proof commands](../README.md#reproduction). Pass `--identical` to `tests/spec/report/regress.py` for the byte comparison with the baseline CLI.
