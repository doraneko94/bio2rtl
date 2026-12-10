# Functional architecture and semiconductor mapping

Run `bio2rtl spec program.dis`. Open `build/spec/report.html` or read `report.json` and `architecture.svg`. The executable uses its embedded device catalog. The optional `-o DIR` selects another output directory.

## Reading connections

The overview identifies independent functions and external pins. Directed connections name the producer, output port, consumer, input port, width and role. A shared ID denotes one circuit with multiple consumers. Clock, initialization, enable and data signals retain separate roles. High-level blocks, observable word cuts and their logic describe alternative granularities. Adding their instance counts together would double-count hardware.

The functional block view contracts combinational paths between stored state, sampled edges, comparisons and recognized subgraphs. Its edges are dependencies. The logic view retains operand order, masks, conditional writes, priority clears and prior-value publication. Read the mask alongside each stored width; fixed lanes require no variable state. Inputs with only an event recurrence have a separate scope. An unavailable expression or timing boundary remains open. Initialization at the recovered boundary has its own status, separate from power-up and instruction loading.

## Mapping and timing

A discrete placement identifies packages, roles, shared clock pins and signal nets. Where a numbered package pin is available it is listed. Other endpoints retain symbolic roles. Incomplete assignments and insufficient modeled hold margins remain visible. MCU placements identify physical timers, PIO programs, CPU work and unallocated resources. The presentation prioritizes output coverage and timing evidence, then IC count and installed SRAM. Check the architecture-specific throughput estimate, available peripherals and exact timer settings before choosing among similarly sized parts. Source-synchronous GPIO sampling and physical asynchronous event detection have distinct aperture requirements.

## Verification and maintenance

The instruction decoder, event simulator, sampled transfer, BDDs and word DAG are shared with bio2rtl. Changes to signal classification and graph projection belong in `src/spec/architecture.rs`. Diagram layout and tables consume that structure in `src/spec/report.rs`. New components use `technology/deployment/devices.json` and the corresponding resource model. The allocator and package mapper consume the recognized functions or lower-level cuts. The timing and capacity models remain separate from logical transfer equality.

For a sampled BIO the following developer check regenerates logic from the JSON port connections. It proves equality on retained state against the unsliced word transfer, then checks reset and inductive data/OE publication against the sampled RTL. Yosys is optional for the ordinary CLI.

```sh
bio2rtl spec docs/chip-selection/hold6/program.dis -o build/hold-proof
python3 tests/spec/circuits/prove_architecture.py "$(command -v yosys)" build/hold-proof --mutations
```

[Generated diagrams and reports](chip-selection/README.md) · [Module index](chip-selection/SOURCES.md) · [Development timing and board verification](BIO2SPEC_PRODUCTION.md)

Three saved counterexamples exercise different boundaries. Narrowing a data bus changes the [initialized state transfer](chip-selection/architecture/counterexamples/narrowed-capture.json). Swapping physical lanes changes the [package output](chip-selection/architecture/counterexamples/swapped-package-pins.json). Changing the reset polarity changes the [numbered capture circuit](chip-selection/architecture/counterexamples/inverted-reset.vcd). Reproduce the first with the graph mutation command above. The physical checks use `tests/spec/prove_packages.py` and `tests/spec/production/packages.py`.
