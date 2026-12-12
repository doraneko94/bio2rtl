# MCU peripheral selection

Run `bio2rtl spec program.dis -o build/selection`. Open `report.html` for the product comparison and `architecture.svg` for the functional graph. The machine-readable product choices are under `semiconductor_selection.microcontrollers[].attempts` in `report.json`. A configuration index refers to the actual assigned channels and implementation in `allocation.configurations`. New resource plans carry their pin assignments directly. The normal CLI uses the embedded catalog offline.

## Reading the estimates

* **PERIPHERAL_ONLY** describes a configuration with assigned output coverage and zero CPU interventions after startup. Check the configuration’s timing and initialization conditions.
* **PERIPHERAL_AND_CPU** identifies the tasks supplied by hardware and the residual CPU work. A **DESIGN_CANDIDATE** still needs implementation or timing checks. A **CONDITIONAL** rating retains the existing allocator’s coverage and service screen. Each product can have several distinct routes.
* **CPU_DATAPATH** includes implementations where a timer paces a software update. Pin capacity and voltage are package constraints. Program reservation, CPU service budget, GPIO-bank skew and the available routing templates are implementation constraints.
* For a service cost of (C) clocks, CPU clock (f) and an offered rate (r), demand on the core is (rC/f). Busy polling can occupy the remaining cycles. The modeled CPU ceiling excludes interrupt entry, FIFO backpressure, bus arbitration and external flash misses. A configured peripheral rate and a system service ceiling have different meanings. Costs and memory reservations describe the reported lowering. Register allocation, stack and interrupt storage depend on the eventual firmware.
* I²C byte service uses nine SCL clocks per byte including ACK. Check `body_fits_byte_interval` and the remaining clocks at each bus speed. The first transmitted byte or ACK can have an earlier deadline. Start/stop processing, stretching, pull-ups and worst-case interrupt latency need separate validation. SPI or UART substitution requires framing and edge evidence.

## Resource assignment and scope

| Existing entry point | Use in this screen |
|---|---|
| allocation, pio, timer, strobe | Keep the recognized functionality and the original channel, shared counter, PWM phase, PIO memory and startup checks. |
| sample_bank, sample_port | Preserve autonomous strobe-driven storage and single-bank CPU workers. Multi-bank plans retain their skew and masked-publication conditions. |
| partition, service, workload | Reuse the existing PIO worker and INTERP bindings. Traverse the reachable word DAG with the bound roots replaced by their actual input dependencies. Price the remaining arithmetic, packing, FIFO readiness checks, MMIO and serialized worker time. Count the saved intermediates at the state commit. Equivalent partition bindings appear once in the product screen. |
| mcu_resources, selection | Test additional known routes against the physical pin and timer profiles. Combine existing static PWM matches with capture and a separate software publication timer when the counter settings and pin owners coexist. Attach implementation costs and remaining checks to the same product record. |

**RP2040 and RP2350A.** A periodic sampler occupies one PIO0 state machine and one instruction word. One 32-bit autopush enters its unjoined RX FIFO. DMA channel 0 reads PIO0.RXF0 on DREQ_PIO0_RX0 and writes one aligned SRAM word. The CPU polls completion, publishes the previous result, processes the saved word and rearms DMA. Program memory, FIFO, pin capacity, integer clock divider, instruction delay and service interval constrain this route. A DMA channel transports data. Arithmetic still executes in the residual state kernel. The normal rate for an image without clock metadata is an illustrative 1 ksample/s. [RP2040](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf) · [RP2350](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf) · [DMA requests](https://www.raspberrypi.com/documentation/pico-sdk/hardware.html)

**STM32G031K8.** A proven wrapping counter and independent capture can share TIM2 at the same prescaler and reload. PA0/CH1 supplies the count clock, PA1/CH2 latches CCR2, and DMA1 channel 1 consumes TIM2_CH2 via DMAMUX. The CPU owns priority reset, stale-capture exclusion and the next publication. Raw edges must correspond to sampled events. An independent single-edge detector can instead use TIM2 capture and TIM3 pacing. A matched waveform may also occupy TIM1 on PA8. Firmware must align the first published level and the alternate-function switch. [STM32G031K8 package and electrical data](https://www.st.com/resource/en/datasheet/stm32g031k8.pdf) · [RM0444 timers and DMA](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf)

**AVR32DA28 and ATtiny402.** A single live Boolean edge root can use EVSYS→TCB0 while TCA0 paces the original recurrence and publishes the staged outputs. Only the captured edge replaces that root. An IRQ-free polling plan requires an unambiguous sampling interval, no intervening opposite transition that would hide a pulse from BIO, and no capture overwrite. A timestamp carries no implicit guarantee of source phase. ATtiny402 also has a five-pad PORTA worker with its programming pin reserved, and a routed TWI target. [AVR DA package data](https://ww1.microchip.com/downloads/aemDocuments/documents/MCU08/ProductDocuments/DataSheets/AVR32DA28-32-48-Data-Sheet-DS40002228.pdf) · [ATtiny402](https://ww1.microchip.com/downloads/en/DeviceDoc/ATtiny202-204-402-404-406-DataSheet-DS40002318A.pdf)

## Reproduction

Build the two commits in separate checkouts, then run these commands from the newer checkout. The development tests use Python, Icarus Verilog, Yosys and GNU time. The checked-in independent vectors and disassemblies were frozen in commit a5710c6 before the allocator changed. Rebuilding the images additionally uses the official bio-sim sources and assembler described in the acceptance suite.

```sh
cargo build --locked --release
cargo test --locked --all-targets --all-features
python3 tests/spec/circuits/architectures.py target/release/bio2rtl build/fixed
python3 tests/spec/mcu-resources/evaluate.py /path/to/base/bio2rtl target/release/bio2rtl /path/to/yosys build/mcu-evaluation --fixed build/fixed
python3 tests/spec/mcu-resources/freeze.py /path/to/bio-sim build/frozen /path/to/bio_sim
```

The official simulator trace and initialized transfer proofs cover the BIO and its extracted circuit. MCU assessments are product and service estimates. Board measurements and hard deadlines remain open. [Evaluation](evaluation.md)

For the final blind replay use `python3 tests/spec/mcu-resources/blind/check.py check build/blind target/release/bio2rtl /path/to/yosys`. To reproduce the before/after product status census, run the base executable with `architectures.py` into a second directory and pass that directory with `--base-fixed` to `evaluate.py`. [Full regression receipts](regression.json) · [Blind suite outcomes](blind.json)
