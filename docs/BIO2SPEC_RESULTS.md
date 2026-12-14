# Function recognition and replacement proposals

For the submission demos, see the [counter and serial PDM reports](../README.md#reports) and the [current verification record](report-design/corrections/README.md). The datasets below document earlier development runs. Their counts refer to the inputs and catalog used for each run.

These results use the standalone Rust `spec` command on executable BIO listings. Catalogued capacity, allocated resources and product qualification are separate results. The instructions for regenerating the English HTML, JSON, PIO assembly and proof logs are in the [allocation guide](BIO2SPEC_ALLOCATION.md).

## Discrete IC selection from compiled C

On 39 positive source configurations covering five transfer families, the original selector returned the expected whole design for 5 and the revised selector for 39. Thirteen behavior mutations, four wiring changes and two package-capacity controls have separate scores. The [evaluation report](compiled-ic/README.md) records first-run holdout results, comparisons with the official BIO simulator, sampled equivalence proofs and limits observed on unmodified upstream C programs.

## Generality evaluation from da7f54d

See the [per-program results, independent cohort, memory scaling and hardware checks](../tests/spec/generality/README.md). The eight-counter plus toggle BIO now fits on one RP2040. A terminal-count pulse uses one PIO SM. Relative PWM phases can use synchronously enabled hardware counters. The historical results below retain the earlier search limits and proof scopes.

## Sampled platform results, 2026-12-09

The reference for the comparisons below is `51dd843`. All fixtures enter through `bio2rtl spec` with a machine listing. The new configurations use the same decoded instructions, initial conditions, output enables and Quantum updates as circuit analysis. All replacement boards and all pin-to-pin time measurements have status **NOT_TESTED**. The reports expose the remaining requirements for each proposal.

| Executable and result | Configuration and operating point | Check |
|---|---|---|
| `parallel`, cost and package count | 14 ICs become 5. One LTC6900, one SN74LV393A, two SN74LV273A and one SN74LVC1G74. All 12 logical FFs remain. Eleven fit two CLR-compatible octals, the toggle needs complementary feedback. | Independent SAT for both counts, phase and all nine output bits, plus SAT on actual D/Q pin bindings, reset, hold and capture. Swapped pad and package pins each have a saved counterexample. |
| `parallel`, same host sample period | BIO 1 MHz and Quantum 256 give 256 µs. In the original 3 SM / 15-word frame the SM clock divider is 6,144 and publication takes 51.2 µs. PWM0A plus 3 full-speed SMs / 20 words gives DIV=1, TOP=30719, CC_A=15360 and a digital input test to publication time of 8.33 ns. | Official BIO finite reference at 512 samples. Assembled PIO follows the independent expected counts, phase and staged pins. Exact sample period. Zero tolerance gives PARTIAL MATCH for the new model. Absolute pad phase, skew and response remain unverified. |
| `four`, `mixed` | On RP2040 or RP2350A, four independent 4-bit counters and a toggle use PIO0 4 SM / 15 words, PIO1 1 SM / 5 words. Opposite input polarities in `mixed` require 30 and 5 words. Each block can hold 32. | 512 frames per program. Counts remain local. Both blocks read PWM0A on GP0. The fixed-function search on `four` reached the 256-node limit. A global optimum is unknown. |
| `nine_workers` | Eight independent one-bit counters share a register in the input BIO. With the extra periodic output all three RP2350A PIO blocks are needed (4/15, 4/15, 1/5 SM/words). The same nine-worker implementation exceeds the two-block RP2040 capacity. The fixed-function walk also exhausted its 256-node budget. | Relocated pioasm instructions and all nine result bits over 512 samples. |
| `parallel`, split across chips | RP2040 ×1, SN74LV393A ×1 and SN74LVC1G74 ×5. One counter uses a sample FF, a counter channel and four publication FFs. The MCU uses PWM0A and 2 SM / 20 words. GP0 drives the external and internal sample path. | 512 frames in a combined pin model. Hold levels across the external FF aperture and through the PIO input observation. Physical skew is unknown. |
| `aligned_pwm` | STM32G031K8 TIM3 CH1/2 (PA6/PA7 AF1), PSC=15, ARR=15, CCR1=4, CCR2=12, CNT=13. AVR32DA28 TCA0 WO0/1 (PA0/PA1), CLK_PER=1 MHz, DIV1, PER=15, CMP0=4, CMP1=12, CNT=13. | All phases in three cycles. At the illustrated timer tick of 1 µs the output is 62.5 kHz with 25% / 75% duty. The allowable integer sample scaling is 1–4096. ATtiny402 lacks a second modeled output route. No firmware build for STM32 or AVR. |
| `timer_and_pwm` | A counter tap (period generator) and a comparison on the same count share TIM3 or TCA0. The two waveforms are high for eight and four of every 16 samples. The counter starts at one and both pads start Low. At the 1 MHz timer tick use TOP=15, compare values 8 and 4, and start CNT at 9. | Both peripheral models compared over four complete periods against the independently calculated levels. |
| `independent_phases`, `aligned_different_pwm` | STM32 TIM3 and TIM1, with distinct counters for 16- and 8-tick periods. The first listing uses independently stored phase words. | Assignment checks reject one shared TOP. Synchronized cross-timer launch is unverified, giving PARTIAL MATCH. |
| `window`, `window_falling` | One 27-word PIO worker implements timer expiry, modulo-16 count and retained result. Every eighth sample captures the working count including an edge on expiry. It then clears the active count. | 512 frames and 8,192 combinations of retained count, live count, phase, input and edge history for each polarity. The checker executes assembled instructions. |
| `word32`, `word64` | 8 / 16 falling-edge 4-bit channels from 4 / 8 SN74LV393A packages. Q3 clocks the next section. The previously sampled MSB is presented on the output pin. | SAT checks the full 32/64-bit addition and output tap on arbitrary current counts. Cutting carry produces counterexamples. Modeled single-FF capture paths are 221.5 / 433.5 ns under specified component conditions, before PCB delays. Repacked FFs require new path checks. |
| `trigger_pulse`, `meter` | The input-count-triggered one-tick pulse retains an unresolved output. The 32-bit current/32-bit previous meter is recognized, with a complete allocation open. | Negative check for unintended complete match on the pulse. Existing timing regression on the compiled BIO meter. |

The parameterized sample rates at 120 MHz are **discrete**, from 120 MHz/(255 × 65,536) to 120 MHz/32. A host at 2 MHz with Quantum 256 gives TOP=15359. A requested 350 MHz host with Quantum 64 exceeds the 3.75 MHz strobe schedule maximum. The nearest setting is DIV=1, TOP=31 with 83.81 ns absolute sample-period error. This input exercises the configuration boundary. It does not establish that the BIO loop can retire at that rate. For an inexact integer-period request the report gives the nearest representable setting and its rational period error. Fractional-Quantum source behavior requires a separate scheduling model.

| Chips per assembly, USD | 100 per part | 500 per part | 1,000 per part |
|---|---:|---:|---:|
| Original discrete configuration | 8.72320 | 7.90768 | 7.71975 |
| Packed discrete configuration | 5.99320 | 5.48716 | 5.36398 |
| MCU and external counter | — | 2.62680 | — |
| RP2040 alone / RP2350A alone | — | 0.80 / 0.90 | — |

These are chip subtotals using the recorded 2026-12-09 quotes. Reel and cut-tape conditions, sellers and minimum quantities accompany each line. The resistor, supply decoupling, MCU clock and boot storage, PCB, programming, firmware and assembly do not have a complete common quote. The report identifies separate best observed options by price tier and IC count. [Part profiles, sources and price tiers](../technology/deployment/devices.json)

The 33 executable cases comprise 22 linked Quantum listings, ten event listings and the pulse-width meter. Four additional host evaluations use the same composite machine image. The archive contains 37 English JSON/HTML report pairs and the generated PIO/SDK C sources. The RP2040 fixture and both the two- and three-block RP2350A fixtures compiled and linked with Pico SDK 2.2.0 and arm-none-eabi GCC 10.3.1. Target execution remains untested.

[Machine-readable verification summary](baseline/bio2spec-platform.json) · [English reports, source programs, generated code, proof logs and counterexamples](baseline/bio2spec-platform-evidence.tar.xz)

## Baseline at 51dd843

### Programs and outcomes

One tick is one Quantum sample. A width in the table describes the recovered state or observed word. For legacy event models the internal bit width can be unknown even when the complete output sequence is known. PIO figures are used state machines / unique instruction words in one 32-word block on either the RP2040 or the RP2350A. A listed design is conditional on the stated sampling, initialization and electrical contract.

| Executable test | Recovered behavior and connection | Example result | Verification |
|---|---|---|---|
| `parallel` | One toggle every tick; two independent 4-bit falling-edge counters on GPIO0 and GPIO1. All nine result bits published one sample later. | PIO 3/15; one oscillator, one dual counter and 12 D flip-flops | BDD identities, official BIO waveform, assembled PIO and ideal discrete SAT |
| `alternate` | Same graph with different registers, symbol and operand order | Same two configurations; PIO 3/15 | GNU assembly, graph and resource checks |
| `packed` | Two independent 4-bit fields in the same register, plus periodic output | Same two configurations; PIO 3/15 | Packed machine transfer and separate state assignments |
| `rising` | Both 4-bit counters increment on sampled rising edges | PIO 3/15; falling-counter package uses complementary sample outputs | Actual assembled PIO transitions and edge wiring |
| `mixed` | One rising and one falling 4-bit counter, plus periodic output | PIO 3/27; two polarities on separate counter channels | Actual assembled PIO transitions and edge wiring |
| `three` | Three independent 4-bit falling-edge counts, plus periodic output | PIO 4/15; discrete LTC6900 ×1, SN74LV393A ×2, SN74LVC1G74 ×17 | Four simultaneous SM assignments and two physical dual-counter packages |
| `shifter` | Serial input shifts toward higher bit numbers; four output taps on one shift register. A separate periodic output and 4-bit counter remain. | PIO 3/18; discrete includes one SN74LV595A with tied shift/storage clock | All four taps, preceding sample, 32 assembled PIO frames |
| `word32`, `word64` | One falling-edge carry chain of 32 or 64 bits. The output selects tap 31 or 63. The 64-bit carry crosses word boundaries. | Complete replacement unavailable; limited counter width, no cascaded-package/high-tap PIO model | Carry identities and tap index; existing wide suite independently tests all result bytes of the full-width handshake programs |
| `shared_pwm` | 2 outputs from one 4-bit phase; respective high times 4/16 and 12/16 ticks | PIO 2/10. STM32 TIM3 can assign two compare channels with one TOP; initial enable remains open. | Machine waveform, PIO phases and shared timer check |
| `different_pwm` | Linked phase, periods 16 and 8 ticks; high times 4 and 6 ticks | PIO 2/9. One TIM3 cannot implement both TOP values | Assembled waveforms and conflicting timer periods |
| `window` | 3-bit timer expires each 8 ticks; rising-edge 4-bit counter; 4-bit register captures the working sum before clear | Functions identified; complete capture/clear routing unsupported | Whole-word control and data dependencies and priority checks |
| `meter` | 32-bit current pulse width and 32-bit retained result; sampled High counts, Low captures, clear has priority. All four byte selections visible during the next measurement. | Complete replacement unavailable. With the associated project, resolution 256 µs and maximum 1,099,511.62752 s | BDD recognition; separate existing arithmetic, pin and retention tests |
| `clock_divider_by4` | On rising edges, output repeats 1001; High for 2/4 | PIO 1/12. Direct SN74HC393 differs in edge and phase | State closure; existing event proof and deployed ULX3S regressions |
| `falling` | On falling edges, output repeats 0110 from zero | SN74LV393A ×1, second counter bit; PIO 1/12 | Full event-state cycle and part comparison |
| `clock_divider_by4_75pct` | On rising edges, High for 3/4 | PIO 1/12; half-duty counter output excluded | Event-state cycle and duty |
| `serial_pattern_1101`, `set_after_3_rises` | Rising-edge prefixes followed by a held value | PIO 1/12 and 1/9 respectively; binary divider excluded | Prefix, cycle and stability |
| `bus-20`, `bus-21`, `bus-41`, `bus-42`, `bus-43` | SDA/SCL address response on isolated START/address transactions; both read and write. Original address 0x42. | Dedicated expander address conflict for 0x41–0x43; 0x20/0x21 overlap with catalog range. Register file, bus timing and pad equivalence remain open. | 128 read and 128 write addresses per program; empty executable search path |
| `unclassified` | Recovered phase and counter; an additional output has an unresolved Boolean function | Partial allocation only | Residual preserved and full match rejected |
| `phantom` | Machine encoding can trigger an unintended BIO timing effect | Unsupported | No match granted on unsupported machine semantics |

A sampled digital input can change twice between reads. The equivalence contract requires the relevant levels at the sample instants. The clock values below describe particular operating points.

### Three-function configuration at baseline

| Parameter | Dedicated IC implementation | One MCU implementation |
|---|---|---|
| Parts | LTC6900 ×1, SN74LV393A ×1, SN74LVC1G74 ×12 | RP2040 ×1 or RP2350A ×1 |
| Timebase | DIV tied to V+, SET to V+ through 20 kΩ gives nominal 100 ksample/s | 12 MHz system clock / 24 = 500 kHz SM clock. Each sample takes 5 clocks. GP0 carries the 50 kHz periodic output. |
| Two independent counters | Separate physical channels of the 393A. Two DFFs capture the inputs, one DFF holds the oscillator phase; nine DFFs publish the previous results. | PIO0 SM1 and SM2 share 12 words at offset 3. GP1 and GP6 are inputs; GP2–5 and GP7–10 are the respective 4-bit outputs. SM0 uses three words at offset 0. |
| Capacity and timing | At 100 ksample/s, at most 50,000 same-polarity edges/s per input. The specified 35 MHz counter-only rating gives a factor of 700 at the listed supply/load condition. | 3/4 SMs, 15/32 words, 11 pins, zero post-start CPU or DMA interventions. Publication on cycle 1 is 2 µs after sampling at the example operating point. |
| Pricing evidence | At the 100-piece-per-part cut-tape tier, chips total USD 8.72320 for one circuit. | Published reel tiers for 500 / 3,400 chips are USD 0.80 / 0.70 for RP2040, USD 0.90 / 0.80 for RP2350A. |
| Still to verify | Oscillator error, reset and output-enable sequence, board setup/hold, pulse width, load and propagation | Clock startup and pad mux, synchronizer phase, pad delay and reset. Actual RP boards untested. |

Different purchase quantities, external passives, a crystal, boot memory, PCB and software costs prevent a complete cost comparison. The [component database](../technology/deployment/devices.json) records order codes, price sources, retrieval date and source conditions.

With an existing BIO project specifying a 1 MHz core and 256 core periods per Quantum, the same machine code instead requests 3,906.25 samples/s. The PIO model finds the integer divider 6,144 at 120 MHz. The 51.2 µs publication latency exceeds a zero-error target. These are arithmetic settings, not measured RP pin performance.

### Evidence and open work at baseline

* The GNU-linked integration binary has SHA-256 `fdac179fbb58a9a3530439fa219858b0b04fe749c2c2956ea4807e1e8296b56b`. The official four-core wrapper in bio-sim `7e9c9615e1c900c7ddae1c4645a87078b217abc3` ran 262,144 half-clocks. The witness checked all nine output bits and pad enables at each step. In 512 Quantum ticks it observed simultaneous increments 43 times and wraps 13 and 6 times. This is a finite simulation for one host setup and input waveform.
* Pico SDK 2.2.0 pioasm assembled the emitted programs. An independent decoder executed 384 counter transition cases, 32 shift frames, PWM checks and 512 integrated frames of the three relocated state machines. These checks use digital PIO instruction behavior.
* A Yosys SAT miter uses the actual discrete wiring and an independent digital specification. From the initialized correspondence, it checks the next two counts, phase and preceding-sample outputs on arbitrary state/input of a sample transition. Swapping two output bits produces a counterexample. The miter covers settled ideal digital behavior. Physical startup or timing and an arbitrary-duration official BIO-to-board theorem remain open.
* Only part of the catalog has allocation models. General PIO/MCU peripheral co-scheduling, mixed MCU/external-IC designs, FIFO, arbitrary serial communication, full I²C register compatibility, PLL/clock intervals on all hosts, and guaranteed electrical timing of the complete design remain unqualified. Candidate search is bounded. Results can be reproduced using the commands in the [guide](BIO2SPEC_ALLOCATION.md).

The [recorded English reports and evidence](baseline/bio2spec-allocation-evidence.tar.xz) contain 25 program cases plus a second host configuration of the integration case. The archive includes HTML, JSON, PIO source and assembler output, the official witness summary, SAT miter and counterexample. Archive SHA-256 is `a3982547f18c93269eb28e61515fa5bdbc5e4aaebfa5860b563af7122e54fbb2`.

```sh
mkdir -p build/spec-recorded
tar -xJf docs/baseline/bio2spec-allocation-evidence.tar.xz -C build/spec-recorded
```

Open `build/spec-recorded/variants/parallel/report.html` for the implementation options, or `build/spec-recorded/host/example/report.html` for the known host clock. The Rust suite on the implementation commit passed 127 tests with zero failures or ignored tests, versus 122 before the change. Formatting and all-target Clippy passed. Both ULX3S implementations reproduced their archived RTL and bitstream hashes. Five existing TR-1um event circuits passed the pad signal and core/with-support area comparisons. Fifteen wide regions and five whole mapped handshake circuits passed their digital checks; each wide executable also passed its 308-transaction official waveform. The three existing timing circuits retained the reference sizes (597, 313, 208 cells). Historical startup failures, wide L4, and the untested I²C hardware retain their existing status. A new physical test of the discrete or MCU proposals, and a full rerun of the C-alternative and cycle reference campaigns, were outside this validation run.
