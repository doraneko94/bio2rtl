# Selecting parts by sample rate

Run the installed executable from any directory with a BIO disassembly. The default output is `build/spec/report.html` and its machine-readable counterpart is `report.json`.

```sh
bio2rtl spec program.dis
bio2rtl spec program.dis -o build/selection
```

The normal command contains the parts database and works offline. A machine image and an existing host experiment associated with it can supply the original clock and Quantum divider. Without that association, use the frequency bands. The first table gives prototype choices, followed by the operating settings, extracted functions, implementation details, verification and sources. The JSON retains the complete candidate lists, including rejected placements.

[Browse four representative selection reports, inputs and the nine-run summary](chip-selection/README.md). Each report records the mode and input used to obtain its performance figures. The standard command uses the embedded catalog and hardware models. PIO instruction sequences and generated C represent implementation and validation evidence.

Developers can explicitly request linked-image timing for a specific input with `--pico-service` or `--port-packs DIR`. `--cpu-paths` inspects a compiled update kernel. Install the SDKs and tools separately. The normal command launches none of these builds, even if SDK environment variables are set. Complete fixed-direction sample cones also receive an SDK-free CPU operation estimate. The default embeds the text models in the two reports. Use `--emit-models` for separate validation files. An input with unresolved timing, an unsupported operation or a crowded port retains its limitation. [CPU model, scope and validation](BIO2SPEC_OFFLINE_CPU.md) [Developer setup and performance verification](BIO2SPEC_PRODUCTION.md)

## Reading the frequency table

Known host settings are checked as rational periods. Without a known host period the table screens requests in whole samples/s. A timer with clock F, integer prescaler D and count N realizes F/(D×N). Check this predicate in the operating-settings table before choosing the lowest-price implementation. Two adjacent rates inside a screening band can have different exact solutions. The JSON lists alternatives in price order within each comparable basket. Crystal tolerance, startup, the acquisition aperture and pin publication times have separate conditions. A single sampled recurrence with divider Q has a compatible source clock of Q times a realizable target sample rate for throughput. Independent or unresolved timebases need their own constraints.

For the existing variable-duty PWM, the following four **linked CPU implementations** use one MCU per assembly. Prices are USD per assembly at 100 pieces of each part from DigiKey US on 2026-12-10, assuming a regulated 3.3 V supply. The ranges screen exact timer settings.

| Requested samples/s | Lowest priced MCU with a realizable setting | Conditional ceiling, samples/s | Required-parts BOM |
|---|---|---:|---:|
| 1–7 | Below the timer range in these four implementations | — | — |
| 8–61 | RP2040 | 2,000,000 | 3.12250 |
| 62–25,806 | AVR32DA28 | 25,806 | 1.29940 |
| 25,807–164,948 | STM32G031K8 | 164,948 | 1.65890 |
| 164,949–2,000,000 | RP2040 | 2,000,000 | 3.12250 |
| Above 2,000,000 | Exceeds all four CPU service models | — | — |

For example, 10,000, 40,000 and 200,000 samples/s are exact settings on the corresponding AVR, STM32 and RP2040. RP2350A is also a prototype option up to 1,518,987 samples/s under its instruction timing model, at USD 3.69640. Both RP services run at 120 MHz. The linked instruction paths and different timing assumptions require minimum periods of 60 and 79 clocks respectively. The estimates include steady-state poll, GPIO access, work and re-acceptance. They assume exclusive CPU service, aligned SRAM execution and bounded MMIO with no competing bus masters or asynchronous exceptions. The STM32 estimate uses 97 clocks at 16 MHz, the AVR estimate 155 clocks at 4 MHz. Firmware settings used for bench stimulus are recorded separately. Board timing, load and pulse capture remain unqualified.

For a discrete oscillator the subtotal covers the installed RSET. The report separately shows divider-pin selections for that resistor and a tuning range that requires selecting and quoting another resistor. A frequency beyond the priced CPU ranges can therefore still have an unpriced discrete implementation.

The pulse-width meter includes a 1 MHz host clock and Q=256, or 3,906.25 samples/s. The cheaper linked RP2040 service has a modeled ceiling of 1,363,636 samples/s, about 349× the configured sample throughput. RP2350A reaches 1,153,846 samples/s under its model. Both support that exact source period. For six-bit conditional hold the RP2040 CPU model reaches 1,558,441 samples/s. At higher realizable rates through 3,750,000 samples/s the RP2040 PWM-strobed PIO becomes the lowest priced fully quoted candidate. It uses the USD 4.88790 reference board BOM until a corresponding production image is sized. The buffered discrete assembly also has a fitted nominal 10 MHz setting. The pulse-width meter is the only one of these nine inputs with an associated absolute source rate.

## Production flash

GNU readelf program headers locate the boot image, nonvolatile code and data, gaps and SRAM initialization image. The high-water address relative to the start of flash sets the storage requirement. Runtime-only SRAM and ELF debug records are excluded. Each of the 18 application images occupies two 4 KiB erase sectors. Pico image spans are 6,452–6,564 bytes, and Pico 2 spans are 5,976–6,064 bytes. These fixed images use no filesystem or second firmware slot.

| MCU | MCU cost | Flash, old → new | Clock and other board components | Assembly, old → new |
|---|---:|---:|---:|---:|
| RP2040 | 0.76000 | 3.40550 → 1.64010 | 0.72240 | 4.88790 → 3.12250 |
| RP2350A | 1.11240 | 3.40550 → 1.64010 | 0.94390 | 5.46180 → 3.69640 |

The reference part has 128 Mbit (16 MiB). The selected W25Q16JVSNIQ TR has 16 Mbit (2 MiB), uses 3.3 V QSPI and the supported Winbond boot command family. The price saving is USD 1.76540 per assembly. The 12 MHz crystal, load capacitors, decoupling and regulator network retain the original values. Smaller-flash production boards use SWD to program the sized ELF. The stock Pico 2 USB image can include the RP2350-E10 block near the end of the 16 MiB XIP window. Use its UF2 on the designated development board. Implementations without a sized linked image retain their reference flash profile. The BOM excludes PCB fabrication, assembly, tax and test. Baochip savings require a comparable Baochip BOM. [Distributor SKU](https://www.digikey.com/en/products/detail/winbond-electronics/W25Q16JVSNIQ-TR/6193780) · [RP2350 hardware design](https://datasheets.raspberrypi.com/rp2350/hardware-design-with-rp2350.pdf)

## Synchronous discrete logic

For the six-bit falling-edge capture, the shortest launch-to-capture path has a guaranteed minimum of 1.0 ns into a register requiring 1.5 ns hold. The resulting −0.5 ns lower bound at zero skew leaves hold unqualified. The alternative places an identity multiplexer in each affected data path. Both data inputs receive the same net. Select and enable are tied low. Six paths use two quad packages. The clock and publication edge are preserved. The full placement is LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×5, SN74LV273A ×1, SN74LVC1G74 ×1 and SN74LVC574A ×1. The original 8 IC reference costs USD 7.76000, the 10 IC alternative USD 8.90100. Each includes its clock, supervisor and required passives.

The new minimum hold margin is +0.5 ns at zero skew. Capture may occur at most 0.5 ns after launch under the specified delay tables. The setup period is 60 ns, leaving 9,940 ns slack at the installed nominal 100 kHz. Setup slack is 40 ns at 10 MHz before board and skew allowances. Both margins require the documented voltage, load and temperature and placement-specific skew. The post-initialization pin-net recurrence is checked by induction and by a deliberately miswired negative control. Verify reset recovery, board loading and edge timing on the actual layout. [TI SN74LV273A](https://www.ti.com/lit/ds/symlink/sn74lv273a.pdf) · [TI SN74LVC574A](https://www.ti.com/lit/ds/symlink/sn74lvc574a.pdf) · [TI SN74LV157A](https://www.ti.com/lit/ds/symlink/sn74lv157a.pdf)

The existing five-IC dual-counter assembly uses two four-bit falling-edge channels and a periodic output. With 20 kΩ installed the fitted divider gives nominal 100 kHz. Other divider pins give 1 and 10 MHz. Changing DIV and RSET within the characterized 20–400 kΩ range gives a nominal tuning envelope of 5 kHz–10 MHz. The setup path takes 52.5 ns (19.05 MHz ceiling), the zero-skew hold margin is +1 ns and the minimum clock high and low widths are 6.5 ns. The SN74LV393A component rating is 35 MHz. The modeled circuit's 10 MHz sample ceiling also requires stable input levels for longer than a sample period plus the 6.5 ns setup and 1 ns hold aperture, actual clock fanout consistent with the duty specification, and a valid reset sequence. At the installed setting both input levels must exceed 10,007.5 ns. At the model ceiling both must exceed 107.5 ns, which limits the maximum same-polarity event rate for all input phases to below approximately 4.65 MHz before jitter. The USD 6.10640 subtotal excludes the external reset source. Supply the reset levels and release sequence in the allocation before the first sample. [LTC6900 datasheet](https://www.analog.com/media/en/technical-documentation/data-sheets/6900fa.pdf)

## Three Pico bench comparisons

For optional local validation, run the developer qualification script below to generate the bench files under its output directory. Each manifest identifies the instrumented UF2 and source hash. Power each board by USB, join Pico GND (header pin 3) to Dabao and the analyzer, and use 3.3 V signals. Hold BOOTSEL while connecting the Pico and copy the selected UF2. Start acquisition before releasing RUN or cycling power.

| Test and firmware under bench/ | Inputs on Pico | Observe on Pico | Expected sampled behavior |
|---|---|---|---|
| Pulse width, meter-pico/service.uf2 | GP0 gate, GP1–2 byte select, GP3 clear | GP4–11, GP22 marker | Preserve the last high interval during the next measurement. Clear has priority. |
| Conditional hold, hold6-pico/service.uf2 | GP0 trigger, GP1–6 data | GP7–12, GP22 marker | Capture on falling edge, hold across other samples. |
| Same hold, hold6-pwm-pico/measure.uf2 | GP1 trigger, GP2–7 data | GP0 strobe, GP8–13 data | Same falling-edge recurrence with the hardware-strobe pin map. |
| Period and two counters, parallel-pico/service.uf2 | GP0 and GP1 event inputs | GP2–5, GP6–9 counts, GP10 periodic, GP22 marker | Two independent modulo-16 falling-edge counters with simultaneous changes. This image runs the full CPU recurrence. |

Use the locally generated change sequences in meter.csv, hold6.csv and parallel.csv. Nominal sample intervals are 256,000 ns for the meter and 1,000,000 ns for the others. Exercise both polarities, independent and simultaneous transitions, pulses shorter and longer than a sample interval, wrap and restart. Sweep the external frequency and high/low widths independently. The reference checks against the inputs observed at each acquisition instant. A deliberately sub-sample pulse can be missed by the source. With stable levels require zero output mismatches, correct startup and no missing sample brackets. Record actual supply, load, resolution, each tested frequency and first failure. For single-channel stimulus Dabao PB4 (pin 34) supports the console commands `test clock start` and `test clock stop`. For parallel vectors use a synchronized pattern generator. Use the analyzer's calibrated timestamp resolution to bound latency and resolve narrow pulses.

```sh
python3 tests/spec/production/bench.py stimulus meter build/meter.csv --sample-ns 256000
python3 tests/spec/production/bench.py decode hold6 raw.csv --decoded samples.csv --pwm-strobe --aperture-ns 50 --settle-ns 100
python3 tests/spec/production/bench.py check hold6 samples.csv --manifest bench/hold6-pwm-pico/manifest.json --instrument "instrument ID" --resolution-ns 5 --max-gap-ns 1001000 --record measured.json
bio2rtl spec program.dis --bench-result measured.json -o build/measured
```

Supply the measured analyzer resolution, actual aperture and settling window in place of these examples. CPU marker images use the decoder without `--pwm-strobe`. Imported results cover the identified firmware, conditions and duration. All new board tests currently have status NOT_TESTED. [Capture format and verification details](BIO2SPEC_PRODUCTION.md#bench-procedure-for-pico-and-pico-2)

## Reproduction and maintenance

The nine standard runs use the pulse-width meter, variable PWM, two-counter generator, six-bit capture, serial receiver, byte capture, triggered pulse, saturating tally and vote inputs. Use the ordinary command with each listing. To replay the existing qualification scripts with the SDK, compilers and vendor packs installed:

```sh
cargo build --locked
cargo test --all-features --all-targets --locked
mkdir -p build/production-reference
tar -xJf docs/baseline/bio2spec-production-evidence.tar.xz -C build/production-reference
bash tests/spec/production/qualify.sh target/debug/bio2rtl build/production-reference/inputs build/selection-checks "$BIO2RTL_PORT_PACKS"
```

The catalog in technology/deployment/devices.json owns device timing, board components, flash geometry and quotations. src/spec/flash.rs sizes ELF segments and uses the common BOM pricer. src/spec/package_paths.rs walks the generated nets with both early and late delays. src/spec/discrete_capture.rs generates the alternate wiring and src/spec/allocation.rs submits it to the same timing evaluation. src/spec/procurement.rs supplies the shared implementation metrics to src/spec/bands.rs. src/spec/report.rs renders that result. The existing BIO decoder, state equations, package proof and target-specific instruction timing models remain the sources for logic and performance evidence.

Original RTL startup evidence is associated with the exact machine image and recorded fixture. At Q=256 six of 36 earlier inputs still have finite from-start discrepancies. The additional observation follows the same fetch address over five divider settings; an alternate divider is a separate experiment. These candidates cover the initialized recurrence. Wide L4 remains UNKNOWN.
