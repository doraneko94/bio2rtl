# Functional architecture and semiconductor mapping

Run `bio2rtl spec program.dis`. Open `build/program/spec/report.html` or read `report.json` and `architecture.svg`. The executable uses its embedded device catalog. The optional `-o DIR` selects another output directory.

## Reading connections

The overview identifies independent functions and external pins. Directed connections name the producer, output port, consumer, input port, width and role. A shared ID denotes one circuit with multiple consumers. Clock, initialization, enable and data signals retain separate roles. High-level blocks, observable word cuts and their logic describe alternative granularities. Adding their instance counts together would double-count hardware.

The functional block view contracts combinational paths between stored state, sampled edges, comparisons and recognized subgraphs. Its edges are dependencies. The logic view retains operand order, masks, conditional writes, priority clears and prior-value publication. Read the mask alongside each stored width; fixed lanes require no variable state. Inputs with only an event recurrence have a separate scope. An unavailable expression or timing boundary remains open. Initialization at the recovered boundary has its own status, separate from power-up and instruction loading.

## Executable functional cuts

`architecture.functional_netlist` reconnects named library ports, residual operators, a simultaneous register bank and the prior-Q pad data and enable. The overview and grouped inventories are projections. The complete graph uses LSB-first unsigned word carriers with masks and fixed bits at each output. An internal state model supplies the D equation for its bound register. Reading Q and publishing old values retain their own connections. The update port identifies the observation event. A retired-read graph can exist even when no fixed sample interval or boot guarantee is available.

The word frontend produces normalized expressions, observable slices, feedback and bit functions for both backends. The TR-1um mapper memoizes Boolean expressions by polarity, chooses concrete gates and reuses complements. Flattening to that representation loses word boundaries, feedback identity, chip pins and register update domains. The functional mapper therefore consumes the shared word cuts before Boolean cell mapping. It reuses the same bit operations and existing sequential recognizers. A structural pattern proposes a parameter binding; the model equation must agree with the root bit functions on all observable bits. Small Boolean cones also admit a truth-table cut with up to three independent input pins. The enumerator retains at most twelve nontrivial candidate pin sets per net plus its terminal boundary. These bounds affect discovery. They do not relax equality.

The cover starts at all retained D roots, prefers larger closed cuts, and stops each replacement at its named boundary. A cut cannot consume an intermediate operator that supplies another root or an outside consumer. Unmatched operations remain executable. Product-specific covers use the same closed-cut selector with a restricted offer list. The Boolean site binder matches a fixed truth table or programs a LUT, reserves each numbered channel once, and lists the unplaced nets. Package pin diagrams use these same bindings. They specify a partial physical implementation until the other cuts, sampling, electrical conditions and timing are established.

Add a word model in `technology/deployment/functional_cells.json` and a product's hardware constraints in `technology/deployment/devices.json`. Sequential binders for existing bit-proved recognizers live in `src/spec/functional.rs`. The checker emits independent Verilog from the selected model equations and port graph, then uses the existing word miter and registered pad induction. The physical checker for Boolean sites uses the actual pin mapping and programmed truth values. [Examples and verification evidence](chip-selection/functional-mapping/README.md) · [Unresolved problems and reproductions](research-questions/functional-mapping/README.md)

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

## Maintaining the product screen

The ordinary report compares requirements from the semantic graph with an identified implementation on each product. The state table gives retained variable bits separately from the bit span of the expression feeding each register. The worker model budgets a native schedule, workspace and code storage. Startup, stacks, I/O timing and external boot storage need a separate budget. A programmable bus target with an observed protocol and register map can be a design candidate while its interrupt service remains unevaluated.

Retain the functional catalog, small package bindings, CPU/PIO/peripheral estimators and their validation. The search gives priority to whole-function products, followed by small complete assemblies and identified partial implementations. The package limit is nine. Failure to find a small assembly within the search budget leaves its existence open. For larger logic designs use the FPGA/ASIC flow in bio2rtl. Keep research implementations on a separate branch until adopted. Remove superseded implementations and their exclusive evidence from the active branch after preserving an archive. Maintain the instruction decoder, timing models and semantic checks shared with bio2rtl. Cross-builders and board observations are developer validation tools.

[Selection examples and evaluation](semiconductor-selection/README.md) · [Archived discrete synthesis](https://github.com/doraneko94/bio2rtl/tree/a589dda2cb118433626e394c38cd777d5af87d1b)

### Adding a product or an evaluation image

Register voltage range, package and pin roles in the deployment catalog. The matcher in `src/spec/specialists.rs` compares the recovered reset output and a complete recurring edge sequence, or binds a proved shift-state cut and its guards. The same result feeds the report, SVG and cohort counter. Mark phase or register-map changes as functional alternatives. For an MCU add verified bank routes and model-specific costs to the existing catalog and service model. A GPIO route opens a design option. Publication skew and throughput have independent checks.

Build new C test images with the official assembly rewrite and linked executable-extent scan. The developer wrapper uses a fresh temporary directory and exports the disassembly. Record the official Git revision with the new fixture. Existing frozen images retain their original bytes.

```sh
python3 tests/spec/selection/build_fixture.py "$BIO_SIM" "$BIO_SIM/sw/invert" build/new-input/invert.dis
bio2rtl spec build/new-input/invert.dis -o build/new-input/report
```

Generation requires Zig, Python and RISC-V objdump. Normal selection runs offline using the Rust executable. [Rewritten cohort and comparison](semiconductor-selection/repaired/README.md)

## MCU resource and service comparison

The product screen lists the acquired input, assigned peripheral instances, residual CPU work, and timing conditions. The workload model prices hardware-assisted word cuts, DMA mailbox service and target byte interrupts separately. [MCU peripheral routes, product sources and reproduction](mcu-resources/README.md)
