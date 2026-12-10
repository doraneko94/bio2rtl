# Selecting a CPU without a cross-compiler

Run `bio2rtl spec program.dis` and open `build/spec/report.html`. The two reports contain the allocation, pin mapping, operating-frequency choices, priced parts and the implementation model. For a known source period, the selector checks whether the target timer can represent that rational period. For an unknown clock, each frequency band is a throughput screen subject to the published divider and count limits.

## What the CPU estimate measures

The scheduler consumes the initialized fixed-direction GPIO kernel derived from the existing BIO decoder and word transfer analysis. It follows the dependencies of each state update. It budgets each shared operator or Boolean decision once, preserves old state for simultaneous updates, and accounts for publication of the preceding sample. The timing breakdown separates arithmetic and masks, temporary and state accesses, pin rearrangement, GPIO and timer polling. The working schedule uses an explicitly bounded 2 KiB temporary area and 24 KiB code scenario. Unsupported operations and oversized schedules have no rate under this model.

| Target | Period and I/O resources | Execution scenario |
|---|---|---|
| RP2040 | PWM wrap polling, SIO, 120 MHz | Cortex-M0+, aligned SRAM, no competing bus master |
| RP2350A | PWM wrap polling, SIO, 120 MHz | Cortex-M33 single-issue model with branch and memory costs |
| STM32G031K8 | TIM3, one GPIOA snapshot and publication, HSI16 at 16 MHz | Cortex-M0+ with the existing bus-access allowance |
| AVR32DA28 | TCA0 overflow, VPORTA, reset clock at 4 MHz | AVRxt byte lanes, carry chains, shifts, explicit loads and stores |

The package map covers RP user GPIOs GP0–GP29. The optional Pico service applies its own exposed-header limit. The STM32 and AVR templates require all signals on the modeled port. An exhausted port leaves the multiport implementation open. Competing pad functions, sampling aperture, pad load and clock accuracy require separate checks. [Device catalog](../technology/deployment/devices.json)

`OPERATION_ESTIMATE` describes the hypothetical schedule. `LINKED_CONDITIONAL_ESTIMATE` describes paths through an actual linked image under its stated instruction-fetch and bus assumptions. Hardware templates have their own evidence type. No guaranteed chip-to-chip response time follows from any of these values. In particular, the internal model does not predict compiler register allocation. The RP comparison also changes the pacing resource from PWM to SysTick. Model and price comparisons retain these differences. Without an image-specific flash footprint, the normal CPU candidate uses the reference flash BOM.

The normal report embeds text models. The optional `--emit-models` saves them separately. `--cpu-paths`, `--pico-service` and `--port-packs DIR` request detailed developer evaluation and retain their sidecars. No runtime network service or manufacturer SDK is involved in the default selection.

## Validation on published inputs

The regression runs each of the 36 disassemblies with the original and current executables in a temporary directory with an empty tool search path. Both versions produce all 36 reports. Quantified operating settings increased from 20 inputs to 32. A configuration with an empty unassigned list exists on 32 inputs in both versions. That count covers allocation only. Source startup, event timing and external electrical conditions have separate assessments.

For nine inputs, the comparison uses previously linked conditional services for 28 chip/input pairs. Six exact sample rates per pair give 168 throughput and timer-setting checks. At those points there were 27 conservative exclusions and zero optimistic admissions. At the faster model's own boundary, one of the 28 comparisons is optimistic: the AVR vote update takes 144 modeled cycles versus 227 linked cycles at 4 MHz. Its nominal estimated ceiling is 27,777 samples/s versus 17,621 linked. The other 27 internal boundaries are conservative. These data do not establish a general safety margin. [Full results, cycles, rates, exact selections and unresolved inputs](baseline/bio2spec-offline-cpu.json)

The lowest-priced CPU selection agrees in 38 of 54 input/rate comparisons, including one for which both have no candidate. For variable-duty PWM at 10,000 samples/s both select AVR32DA28. At 40,000 the operation estimate selects RP2040 while the linked comparison admits the cheaper STM32G031K8. At 200,000 both select RP2040. The ordinary CLI also recovers each of these three PWM rates from a host project. Its selected timer uses divider 1 and counts of 400, 3,000 and 600 respectively. At the three rates its complete reference BOMs are USD 1.29940, 4.88790 and 4.88790 at the catalog purchasing quantity. The pulse-width meter's recovered host rate of 3,906.25 samples/s fits the RP2040 schedule at its exact timer setting. The full report also evaluates available CPU-free alternatives.

To reproduce, build the original selector at the published base in a separate checkout, then run from the current repository with Python 3 as the test driver. The driver uses only published disassemblies and timing tables. Filename and image checks in the driver bind the reference measurements to their inputs. The selection code computes CPU capacity from the supplied input.

```sh
cargo build --release --locked --bin bio2rtl
python3 tests/spec/production/offline_cpu.py target/release/bio2rtl \
  ../bio2rtl-85d4fb6/target/release/bio2rtl build/offline-cpu build/offline-cpu/summary.json
```

The nine regenerated reports are under `build/offline-cpu/<case>/`. Historical startup failures identify their original fixture, instruction image, reset, stimulus and Quantum. A different Quantum retains the historical observation and marks the new operating condition unknown. The four unrated inputs and all six original startup discrepancies are retained in the comparison evidence.
