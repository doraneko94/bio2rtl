# Implementation and verification

The normal command starts with the executable BIO listing. The shared compiler models BIO state once. The selection modules consume that representation to match hardware resources, calculate timing and package quantities, and write both report formats.

| Responsibility | Source |
|---|---|
| Command and function graph | [spec entry and FunctionGraph](../../src/spec/mod.rs) |
| BIO decoding and instruction effects | [Machine words](../../src/disassembly/machine.rs), [event simulator](../../src/event_sim/mod.rs), [GPIO transfers](../../src/word_updates/gpio/mod.rs) |
| State updates and basic circuits | [Word expressions](../../src/word_updates/expressions.rs), [sample transfer](../../src/word_updates/gpio/sampled.rs), [circuit cuts](../../src/word_updates/gpio/cuts.rs) |
| Composite function recognition | [Sampled behavior](../../src/spec/recognition.rs), [connected groups](../../src/spec/groups.rs) |
| Part specifications and physical resources | [3.3 V parts and physical constraints](../../technology/deployment/devices.json), [resource search](../../src/spec/search.rs), [allocation](../../src/spec/allocation.rs) |
| Dedicated IC implementation | [Package wiring](../../src/spec/discrete_capture.rs), [register banks](../../src/spec/registers.rs), [subgraph cover](../../src/spec/cover.rs) |
| MCU peripheral allocation | [Physical timer and channels](../../src/spec/timer.rs), [sample ports](../../src/spec/sample_port.rs) |
| PIO schedules and capacity | [Sample frames](../../src/spec/pio.rs), [PWM strobes](../../src/spec/strobe.rs) |
| Optional CPU execution models | [Generated updates](../../src/spec/cpu.rs), [instruction paths](../../src/spec/cpu_paths.rs), [RP service loop](../../src/spec/pico_service.rs), [STM32 and AVR service loops](../../src/spec/port_service.rs) |
| Timing comparison | [BIO clock](../../src/spec/host_clock.rs), [dedicated IC path timing](../../src/spec/package_paths.rs) |
| Product screening and requirements | [Semiconductor selection](../../src/spec/selection.rs), [ordinary cohort evaluation](../../tests/spec/selection/evaluate.py) |
| Package quantities and candidate comparison | [Package quantities](../../src/spec/parts.rs), [implementation choices](../../src/spec/procurement.rs) |
| SDK-free CPU scheduling and pin binding | [Workload estimate](../../src/spec/workload.rs), [CPU kernel](../../src/spec/cpu.rs), [validation against linked images](../BIO2SPEC_OFFLINE_CPU.md) |
| Frequency bands and exact settings | [Operating-frequency selection](../../src/spec/bands.rs) |
| Port graph and hierarchy | [Functional architecture](../../src/spec/architecture.rs) |
| HTML, SVG and JSON | [Shared report writer](../../src/spec/report.rs) |

The four published examples contain the original input, results and the model source files linked by their reports. The verification summary records the compiler-free and detailed runs separately. [Examples](README.md) · [Functional mapping regression](architecture/regression.json) · [Historical selection evidence](verification.json) · [Developer reproduction](../BIO2SPEC_SELECTION.md)
