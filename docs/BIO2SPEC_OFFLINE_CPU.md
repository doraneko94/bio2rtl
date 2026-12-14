# Selecting a CPU without a cross-compiler

Run `bio2rtl spec program.dis` and open `build/program/spec/report.html`. The circuit diagram, pin mapping, operating-frequency choices and implementation assignments use the same graph as the JSON report. For a known source period, the selector checks whether the target timer can represent that rational period. For an unknown clock, each frequency band is a throughput screen subject to the published divider and count limits.

## Reading a service budget

The unit is one **sample**. It includes acquiring the input pads, mapping them to BIO bits, computing the new state, publishing DATA and OE in the specified order, servicing the timer and returning to polling. Same-polarity edges normally need two distinct observations. Pulse width, phase and jitter still matter. A service fraction of 25% means the modeled work consumes one quarter of the period. An implementation that busy-polls can occupy its core for the remaining three quarters too.

| Evidence in the report | How the cycles are obtained | Conditions to check |
|---|---|---|
| Register schedule, ordinary offline report | Price operations in the recovered transfer. For word DAGs, keep values in four word-sized register slots until last use, charge spilled values and preserve old state through simultaneous commit. For Boolean DAGs, price decision evaluation and its allocated slots. | The four slots are an explicit example allocation. A compiler can eliminate operations, choose different instructions, spill more values or select a different path. |
| SRAM-slot schedule | Price the same transfer with intermediates in memory. On Thumb this also materializes an address per access. | A deliberately expensive implementation under the same clock and bus assumptions. It is **not** a worst-case hardware bound. |
| Linked conditional estimate | Compile and link the actual worker and polling loop. Inspect its instructions, taken and untaken branches, fall-through, return, dispatch and one missed poll. Allow one further clock before the next wrap. | RP service runs in SRAM and uses SysTick. Offline RP scheduling uses PWM wrap. Compiler flags, sample publication and timer therefore matter even at the same clock. |
| Board measurement | No samples were measured on any MCU in this comparison. | **NOT_TESTED**. Guarantee and measured-frequency fields are null. |

The service model keeps operations, state/temporary accesses, pin mapping, GPIO publication, timer and accelerator service in separate cycle accounts. The register schedule can exceed the conservative rate without excluding the device. A modeled rate overrun calls for a different implementation or timing evidence. An unassigned pin bank, an unsupported operation, insufficient package pins and an out-of-range supply each have their own reason. The timer must also realize the requested period exactly. Expand the product row to inspect the underlying attempts, including peripheral-only and mixed CPU/peripheral designs. For I²C the interrupt estimate is per **byte**; the service deadline for ACK and bus electrical timing remain open.

## Instruction costs and clocks

| CPU and memory | Instruction timing used for a service |
|---|---|
| RP2040 Cortex-M0+ | Aligned zero-wait SRAM. Common integer ALU 1 clock, ordinary LDR/STR 2, ordinary conditional branch 1 untaken or 2 taken. Price stack transfers and returns separately. SIO has a dedicated path. [RP2040 datasheet](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf) · [Arm instruction summary](https://developer.arm.com/documentation/ddi0484/latest/) |
| RP2350A Cortex-M33 | ALU and LDR/STR can issue in one clock per register. Charge an adjacent consumer for a load or multiply result, including an address dependency. The data being stored can arrive a cycle later. Complex shifted operands and flag writes have separate rules. Account for branch direction and destination alignment. Folded branches receive no credit. The model prices the Arm core. [RP2350 §3.7.4.9](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf#page=127) · [Arm Cortex-M33 TRM](https://developer.arm.com/documentation/100230/latest/) |
| STM32G031K8 Cortex-M0+ | HSI16, zero-wait flash and SRAM, separate GPIO and TIM3 APB transactions. At 64 MHz flash needs a different wait-state scenario. [STM32 reference manual RM0444](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf) |
| AVR32DA28 AVRxt | Native byte lanes, explicit carries, shifts, VPORT and TCA. Internal SRAM LDS/LDD and STS/STD are priced separately (3 and 2 clocks). One-cycle VPORT operations have a different cost. [Instruction timing by core](https://onlinedocs.microchip.com/oxy/GUID-0B644D8F-67E7-49E6-82C9-1B2B9ABE6A0D-en-US-23/GUID-BA59618D-4850-490B-B176-0BCC3D9438A1.html) · [AVR32DA28](https://www.microchip.com/en-us/product/avr32da28) |
| ATtiny402 AVRxt | The package has six GPIO, including the programming pin, and 256 B SRAM. The allocator has no qualified full CPU service for either demo. Its 20 MHz rating alone gives no sample rate. [ATtiny402](https://www.microchip.com/en-us/product/attiny402) |

The tables assume a dedicated core without preemption, DMA contention or additional peripheral waits. For RP, code and state are in SRAM; simultaneous instruction fetch and data access to a busy bank can still stall. XIP cache misses have no fixed cost in this model. The report keeps an XIP alternative with an unknown ceiling. A watchdog interrupt, another bus master, a flash erase or an asynchronous pad transition requires a new assessment. The optional linked evaluator returns an explicit reason for instructions or control paths it cannot price.

| Part | Equal-clock comparison | Standard analyzed service | Manufacturer operating point |
|---|---:|---:|---|
| RP2040 | 120 MHz | 125 MHz | 133 MHz across process, voltage and temperature at default core supply. A separate 200 MHz mode requires VSEL = 1.15 V. |
| RP2350A | 120 MHz | 150 MHz | 150 MHz at the datasheet operating conditions. |
| AVR32DA28 | — | 4 MHz reset clock | 24 MHz at 1.8–5.5 V with OSCHF configured. |
| STM32G031K8 | — | 16 MHz HSI | 64 MHz in voltage range 1. The 16 MHz zero-wait estimate does not establish a rate at 64 MHz. |

For a 12 MHz crystal and REFDIV=1, example **PLL_SYS** settings (FBDIV, POSTDIV1, POSTDIV2) are 120 MHz (100,5,2), 125 MHz (125,6,2), 133 MHz (133,6,2), 150 MHz (125,5,2) and 200 MHz (100,3,2). These yield VCO frequencies between 1,200 and 1,596 MHz. An actual board must meet its supply and peripheral conditions. The default RP service clocks follow the Pico SDK. [RP2040 §§2.15.3, 2.18](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=180) · [RP2350 datasheet](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf) · [SDK 2.2.0 platform definitions](https://github.com/raspberrypi/pico-sdk/tree/2.2.0/src)

Run the ordinary command without an SDK. For optional developer evaluation, add `--cpu-paths` to inspect the compiled update symbol, `--pico-service` for linked RP whole-service timing, or `--port-packs DIR` for supported linked AVR/STM services. A standalone update-symbol result does not include GPIO or polling. [Reproduction and current comparison](mcu-speed/README.md) · [Machine-readable results](mcu-speed/results.json)

## Historical validation against linked images

The regression runs each of the 36 disassemblies with the original and current executables in a temporary directory with an empty tool search path. The public 66741145 baseline and the functional-architecture revision both produce all 36 reports and quantify operating settings for 32. A configuration with an empty unassigned list exists on 32 inputs in both versions. That count covers allocation only. Source startup, event timing and external electrical conditions have separate assessments.

For nine inputs, the comparison uses previously linked conditional services for 28 chip/input pairs. Six exact sample rates per pair give 168 throughput and timer-setting checks. At those points there were 27 conservative exclusions and zero optimistic admissions. At the faster model's own boundary, one of the 28 comparisons is optimistic: the AVR vote update takes 144 modeled cycles versus 227 linked cycles at 4 MHz. Its nominal estimated ceiling is 27,777 samples/s versus 17,621 linked. The other 27 internal boundaries are conservative. These data do not establish a general safety margin. [Full results, cycles, rates, exact selections and unresolved inputs](baseline/bio2spec-offline-cpu.json)

Each modeled operating band lists the eligible placements. A known host period also requires an exact timer setting. The pulse-width meter’s 3,906.25 samples/s regime fits the modeled RP2040 schedule. Candidate order uses coverage, timing and resource size. [Current report](chip-selection/meter/README.md)

To reproduce, build the original selector at the published base in a separate checkout, then run from the current repository with Python 3 as the test driver. The driver uses only published disassemblies and timing tables. Filename and image checks in the driver bind the reference measurements to their inputs. The selection code computes CPU capacity from the supplied input.

```sh
cargo build --release --locked --bin bio2rtl
python3 tests/spec/production/offline_cpu.py target/release/bio2rtl \
  ../bio2rtl-66741145/target/release/bio2rtl build/offline-cpu build/offline-cpu/summary.json
```

The nine regenerated reports are under `build/offline-cpu/<case>/`. Historical startup failures identify their original fixture, instruction image, reset, stimulus and Quantum. A different Quantum retains the historical observation and marks the new operating condition unknown. The four unrated inputs and all six original startup discrepancies are retained in the comparison evidence.
