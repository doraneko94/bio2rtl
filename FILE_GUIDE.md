# bio2rtl repository file guide

[日本語](FILE_GUIDE_ja.md) · [Submission guide](README.md) · [Windows and WSL](docs/SETUP_en.md) · [CLI](docs/CLI.md)

## Baochip Hackathon 2026

[Counter demo video](https://www.youtube.com/watch?v=G8dgRv0rvxQ) · [Hardware results for both demos](docs/VERIFICATION.md)

See the [counter](examples/counter_capture_8bit/README_en.md) or [serial PDM](examples/serial_pdm_8bit/README_en.md) walkthrough. Paths below are relative to each demo’s directory, with links for shared resources.

| Task | Files |
|---|---|
| Find the C source used for the walkthrough | `bio_sim/main.c` |
| Inspect the assembly source and BIO image | `program.S` (source), `program.dis` (analysis), `program.bin` (execution) |
| Compare discrete IC and MCU options | `report/report.html`, `report/architecture.svg`, `report/report.json`, `wiring.md` |
| [Build the verified Dabao console](README.md#xous-console) | [Build record and input requirements](examples/dabao-console/README.md), [three UF2 hashes](examples/dabao-console/SHA256SUMS.demo) |
| Find the ULX3S signal connections and pin assignments | `project.toml` (signals), `fpga/pins.lpf` (physical pins) |
| Inspect the assembly build | `fpga/core.sv`, `fpga/top.bit`, `fpga/route.json` |
| Inspect the C build’s bitstream and place-and-route results | `fpga/from-c/counter.bit` for the counter or `fpga/from-c/serial_pdm.bit` for PDM, plus `fpga/from-c/route.json` in each demo |
| Inspect the TR-1um circuit and timing proof | `asic/xschem/`, `asic/time-proof.json` |

The [FPGA walkthrough](README.md#demo-fpga) generates `core.sv` from the C build of `counter.dis` with the demo’s `project.toml`. See the [project configuration guide](docs/TOML.md) for explicit clock and timing requirements. The [report and RTL tests](docs/report-design/corrections/README.md) and [Dabao console and upload tests](docs/practical/preflight.md) are documented separately.

Both demos use the Rust CLI. [src/spec](src/spec/) handles component selection and [src/deploy](src/deploy/) generates RTL. Compilation starts in `src/compiler.rs`. The Python entries in the compiler tables describe what older scripts and APIs call. Rust performs circuit generation and verification.

## GitHub / CI
| File | Role |
|---|---|
| `.github/workflows/smoke.yml` | Builds and checks the Rust CLI, compatibility launcher and example circuits. |

## Repository root and compatibility commands
| File | Role |
|---|---|
| `.gitignore` | Excludes build products, virtual environments and caches from Git. |
| `CHANGELOG.md` | Lists changes by release, in chronological order. |
| `FILE_GUIDE.md` | English guide to the demos and repository layout. |
| `FILE_GUIDE_ja.md` | Japanese guide to the demos and repository layout. |
| `LICENSE` | Contains the Apache License 2.0 for bio2rtl. |
| `Makefile` | Provides shortcuts for checking, building and benchmarking examples with Make. |
| `README.md` | English instructions for the counter and serial PDM demos. |
| `README_ja.md` | Japanese README. |
| `RELEASE_NOTES.md` | Summarizes the features and known limits of v1.2.1. |
| `generate_architecture_certificates.py` | Runs optimization and certificate passes on the results of semantic analysis. Collects the evidence used to recover the hardware architecture. |
| `generate_stage6_core_certificates.py` | Generates certificates for candidate core structures, including control and shift logic. |
| `generate_stage7_dynamic_certificates.py` | Generates certificates for shared counters, snapshots of observed state and recurring output-enable behavior discovered during analysis. |
| `generate_storage_relations_certificate.py` | Records proven relationships between storage elements, including shared history and mirrored state. |
| `pyproject.toml` | Defines the Python package, its dependencies and the `bio2rtl` command for the compatibility launcher. |
| `recover_seedless_architecture.py` | Recovers the dedicated hardware intermediate representation (IR) from the semantic model and its certificates without a reference circuit. |
| `requirements.txt` | Lists the Python dependencies. For the compatibility package, `pip install -e .` reads them from pyproject.toml. |
| `run_compiler.py` | Invokes the compiler stages for semantic analysis, certificate-based architecture recovery, TR-1um mapping and schematic generation. |
| `run_semantic_frontend.py` | Runs the semantic front end in isolated stages and prepares the data used by later stages. |
| `verify_generic_core.py` | Checks the core’s cell count, connections and Xschem files against the physical hardware representation. |
| `verify_generic_fullchip.py` | Checks the full-chip design, including the selection, wiring and exported files for power-on reset (POR) and I/O circuits. |

## Python compatibility package (`bio2rtl/`)
| File | Role |
|---|---|
| `bio2rtl/__init__.py` | Initializes the top-level `bio2rtl` Python package. |
| `bio2rtl/__main__.py` | Passes `python -m bio2rtl` to the command-line interface. |
| `bio2rtl/boolean_contract.py` | Defines and checks the input and output requirements for Boolean logic. |
| `bio2rtl/boolean_mapper.py` | Maps a Boolean expression graph to TR-1um logic cells when no specialized mapping applies. |
| `bio2rtl/cli.py` | Python compatibility entry point for older workflows. |
| `bio2rtl/generic_fullchip_export.py` | Adds POR and the required I/O circuits, including open-drain and GPIO support, to the full-chip schematic. The fallback core also uses the PDK’s `TR-1um_5_stdcell` library. |
| `bio2rtl/global_semantic_mapper.py` | Maps several components together so they can share logic. |
| `bio2rtl/semantic_liveness.py` | Traces dependencies back from outputs, stored state, primitives and latches. Removes combinational logic that cannot affect them. |
| `bio2rtl/global_semantic_proof.py` | Checks that the combined logic preserves the behavior specified for the components. |
| `bio2rtl/legal_product_schema.py` | Reads and validates allowed combinations of external events, including older data formats. |
| `bio2rtl/legal_role_synthesis.py` | Derives hardware functions and logic from the operations identified by semantic analysis. |
| `bio2rtl/load_hold_discovery.py` | Finds the conditions under which a register bank loads a value or retains its previous value. |
| `bio2rtl/routed_xschem_export.py` | Generates the Xschem core schematic with routing guides. |
| `bio2rtl/natural_storage_contracts.py` | Specifies how counters, shift registers and other registers update their state. |
| `bio2rtl/neutral_bindings.py` | Associates components with technology-specific implementations independently of protocol names. |
| `bio2rtl/neutral_graph.py` | Builds a protocol-independent graph of component dependencies. |
| `bio2rtl/no_cert_phase40_mapper.py` | Converts the semantic IR directly into conservative hardware when no architecture certificate applies. |
| `bio2rtl/observation_projection.py` | Selects the state and data needed at observation points. |
| `bio2rtl/observation_tx_discovery.py` | Finds recurring state updates during observation and transmission. |
| `bio2rtl/pass_manager.py` | Applies optimization passes as transactions and records PASS, N/A or FAIL for each. |
| `bio2rtl/phase40_direct_lowering.py` | Converts the phase 40 semantic IR directly into a hardware-oriented representation. |
| `bio2rtl/physical_interface.py` | Infers input, open-drain and bidirectional pin roles from reads, writes and direction changes. |
| `bio2rtl/physical_ir.py` | Represents mapped cells, nets and components and exports structural Verilog. |
| `bio2rtl/post_architecture_maturation.py` | Simplifies and optimizes the recovered architecture. |
| `bio2rtl/predicate_projection.py` | Derives the conditions that the hardware must evaluate from predicates in the semantic model. |
| `bio2rtl/project_inputs.py` | Locates `bio2rtl.toml` and the `.dis` listing, reads the project settings and checks their structure. |
| `bio2rtl/proof_bitset.py` | Uses bitsets to check large sets of states and transitions. |
| `bio2rtl/recipe_keys.py` | Derives lookup keys from component behavior and logic to select technology-specific implementations. |
| `bio2rtl/recover_seedless.py` | Recovers architecture components from semantic certificates without relying on protocol-specific names. |
| `bio2rtl/semantic_component_manifest.py` | Lists the recovered components and their interfaces in a manifest. |
| `bio2rtl/semantic_contracts.py` | Builds truth tables and state update rules for each component and compares logic simplifications. |
| `bio2rtl/semantic_projection.py` | Maps the original program state to the reduced state and components. |
| `bio2rtl/stage6_generic_certificates.py` | Provides the common routines used to generate architecture certificates. |
| `bio2rtl/tr1um_declarative_mapper.py` | Maps the dedicated hardware IR to TR-1um standard cells using declarative mapping rules. |
| `bio2rtl/truth_minimize.py` | Finds minimal Boolean covers of a truth table, accounting for don’t-care entries. |
| `bio2rtl/xschem_export.py` | Exports core SPICE and intermediate Xschem data from the physical IR. The final routed schematic omits the temporary cell symbols. |

## Documentation (`docs/`)
| File | Role |
|---|---|
| `docs/CLI.md` | Describes CLI commands and options. |
| `docs/I2C_ELECTRICAL_TEST.md` | Describes the testbench and waveforms used to check the electrical behavior of the I²C full-chip design. |
| `docs/SETUP_en.md` · `docs/SETUP.md` | Explains how to set up Windows and WSL in Japanese. The English version is in `docs/SETUP_en.md`. |
| `docs/TOML.md` | Explains `bio2rtl.toml` settings and syntax with examples. |
| `docs/VERIFICATION.md` | Describes the checks at each stage and what a PASS establishes. |
| `docs/XSCHEM_OUTPUTS.md` | Explains which Xschem files to open for the core and full-chip designs. |

## Examples and references (`examples/`)
| File | Role |
|---|---|
| `examples/BIO_SIM_SOURCES.md` | Locates the C sources for the six sampled examples and the five original C-to-Xschem examples, and explains how to build them with bio-sim. |
| `examples/set_after_3_rises/README.md` | Describes `set_after_3_rises`, its inputs and outputs, and how to run it. |
| `examples/set_after_3_rises/bio2rtl.toml` | Specifies pin, clock and TR-1um settings for `set_after_3_rises`. |
| `examples/set_after_3_rises/bio_sim/main.c` | BIO C source for `set_after_3_rises`. Compile it with bio-sim to produce a `.dis` listing. |
| `examples/set_after_3_rises/set_after_3_rises.dis` | RISC-V disassembly of `set_after_3_rises`. Pass it directly to bio2rtl for analysis. |
| `examples/i2c_gpio_2bit/README.md` | Describes `i2c_gpio_2bit`, its inputs and outputs, and how to run it. |
| `examples/i2c_gpio_2bit/bio2rtl.toml` | Specifies pin, clock and TR-1um settings for `i2c_gpio_2bit`. |
| `examples/i2c_gpio_2bit/bio_sim/main.c` | BIO C source for `i2c_gpio_2bit`. Compile it with bio-sim to produce a `.dis` listing. |
| `examples/i2c_gpio_2bit/i2c-gpio-hw.dis` | RISC-V disassembly of `i2c_gpio_2bit`. Pass it directly to bio2rtl for analysis. |
| `examples/i2c_gpio_2bit/reference/i2c_electrical_benchmark_expected.json` | Records the expected external signals for the I²C electrical benchmark. |
| `examples/i2c_gpio_2bit/reference/i2c_gpio_2bit_fullchip.sym` | Xschem symbol for the full-chip I²C reference schematic. |
| `examples/i2c_gpio_2bit/reference/i2c_gpio_2bit_i2c_benchmark.sch` | Independent I²C benchmark schematic for comparison with generated circuits. |
| `examples/i2c_gpio_2bit/reference/manual_layout_122/i2c_gpio_core.sch` | Reference Xschem schematic of the I²C core for comparison with the generated core. |
| `examples/i2c_gpio_2bit/reference/manual_layout_122/i2c_gpio_core.sym` | Xschem symbol for the reference I²C core. |
| `examples/i2c_gpio_2bit/reference/manual_layout_122/i2c_gpio_fullchip.sch` | Reference Xschem schematic of the complete I²C chip for comparison with the generated chip. |
| `examples/clock_divider_by4/README.md` | Describes `clock_divider_by4`, its inputs and outputs, and how to run it. |
| `examples/clock_divider_by4/bio2rtl.toml` | Specifies pin, clock and TR-1um settings for `clock_divider_by4`. |
| `examples/clock_divider_by4/bio_sim/main.c` | BIO C source for `clock_divider_by4`. Compile it with bio-sim to produce a `.dis` listing. |
| `examples/clock_divider_by4/clock_divider_by4.dis` | RISC-V disassembly of `clock_divider_by4`. Pass it directly to bio2rtl for analysis. |
| `examples/serial_pattern_1101/README.md` | Describes `serial_pattern_1101`, its inputs and outputs, and how to run it. |
| `examples/serial_pattern_1101/bio2rtl.toml` | Specifies pin, clock and TR-1um settings for `serial_pattern_1101`. |
| `examples/serial_pattern_1101/bio_sim/main.c` | BIO C source for `serial_pattern_1101`. Compile it with bio-sim to produce a `.dis` listing. |
| `examples/serial_pattern_1101/serial_pattern_1101.dis` | RISC-V disassembly of `serial_pattern_1101`. Pass it directly to bio2rtl for analysis. |
| `examples/clock_divider_by4_75pct/README.md` | Describes `clock_divider_by4_75pct`, its inputs and outputs, and how to run it. |
| `examples/clock_divider_by4_75pct/bio2rtl.toml` | Specifies pin, clock and TR-1um settings for `clock_divider_by4_75pct`. |
| `examples/clock_divider_by4_75pct/bio_sim/main.c` | BIO C source for `clock_divider_by4_75pct`. Compile it with bio-sim to produce a `.dis` listing. |
| `examples/clock_divider_by4_75pct/clock_divider_by4_75pct.dis` | RISC-V disassembly of `clock_divider_by4_75pct`. Pass it directly to bio2rtl for analysis. |

## Low-level semantic engine

The Rust implementation starts in `src/cli.rs` for instruction and state analysis, `src/edge_model/frontend.rs` for the standalone compiler and diagnostics, and `src/production/` for the staged build. The `semantic_frontend/bio2rtl/` directory provides the historical Python CLI and the data classes returned by its analysis API. The fixed Python engine used for differential tests is archived in [the repository](docs/baseline/python-dfd4404.tar.xz) from commit `dfd4404`.

## Semantic analysis and verification commands (`semantic_frontend/tools/`)
| File | Role |
|---|---|
| `semantic_frontend/tools/analyze_behavioral_control_quotient.py` | Analyzes which control states have equivalent behavior and can be grouped for the next transformation. |
| `semantic_frontend/tools/analyze_corrected_abstract_storage.py` | Analyzes the corrected storage model to prepare inputs for transformation and verification. |
| `semantic_frontend/tools/analyze_correlated_state_groups.py` | Identifies groups of correlated state variables for joint encoding. |
| `semantic_frontend/tools/analyze_dedicated_event_derived_state_parallel.py` | Finds state derived from dedicated events using parallel analysis. |
| `semantic_frontend/tools/analyze_full_boolean_sv_resub.py` | Uses the Rust analyzer to find Boolean expressions that one TR-1um cell can implement. |
| `semantic_frontend/tools/analyze_history_coalescing.py` | Finds opportunities to share stored history. |
| `semantic_frontend/tools/analyze_joint_control_domain.py` | Identifies control conditions that can be analyzed together. |
| `semantic_frontend/tools/analyze_observation_local_packed_bit_specialization.py` | Finds packed bits whose logic can be specialized at observation points. |
| `semantic_frontend/tools/analyze_observation_local_packed_bit_specialization_v2.py` | Runs the second version of the packed-bit analysis at observation points. |
| `semantic_frontend/tools/analyze_observation_local_state_specialization.py` | Identifies state that can be specialized at observation points. |
| `semantic_frontend/tools/analyze_observation_storage_projection_v2.py` | Runs the second version of the analysis that selects storage required at observation points. |
| `semantic_frontend/tools/analyze_phase_local_state_elision.py` | Finds state that can be omitted during specific execution phases. |
| `semantic_frontend/tools/analyze_phase_local_state_elision_v2.py` | Runs the second version of the phase-specific state analysis. |
| `semantic_frontend/tools/analyze_protocol_counter_ownership.py` | Determines which part of a protocol controls each counter. |
| `semantic_frontend/tools/analyze_protocol_counter_ownership_generic.py` | Runs the general analysis of counter ownership across protocols. |
| `semantic_frontend/tools/analyze_register_bit_liveness.py` | Determines which register bits can still affect later behavior. |
| `semantic_frontend/tools/annotate_corrected_abstract_storage.py` | Adds the corrected storage analysis to the existing intermediate representation. |
| `semantic_frontend/tools/build_behavioral_direct_table.py` | Builds a table that represents the analyzed behavior directly. |
| `semantic_frontend/tools/build_correlated_group_encoded_sv.py` | Generates candidate SystemVerilog with a shared encoding for correlated state variables. |
| `semantic_frontend/tools/build_dead_high_bit_elided_sv.py` | Generates SystemVerilog that omits unused high bits. |
| `semantic_frontend/tools/build_derived47_candidate.py` | Builds the `derived47` candidate from the state analysis. |
| `semantic_frontend/tools/build_history_coalesced_sv.py` | Generates SystemVerilog that shares stored history. |
| `semantic_frontend/tools/build_jointctrl_cached.py` | Builds a candidate that caches joint control results. |
| `semantic_frontend/tools/build_legal_qualified_edge_product.py` | Builds the combined model of permitted events and qualified edges. |
| `semantic_frontend/tools/build_observation_local_packed_bit_specialized_sv.py` | Generates SystemVerilog with packed bits specialized at observation points. |
| `semantic_frontend/tools/build_observation_local_state_specialized_sv.py` | Generates SystemVerilog with state specialized at observation points. |
| `semantic_frontend/tools/build_observation_storage_projected_sv.py` | Generates SystemVerilog for the storage selected by the observation analysis. |
| `semantic_frontend/tools/build_packedmask_storage_candidate.py` | Builds the packed-mask storage candidate. |
| `semantic_frontend/tools/build_phase_local_state_elided_sv.py` | Generates SystemVerilog that omits state during phases where it is unnecessary. |
| `semantic_frontend/tools/build_protocol_counter_semantic_bridge_sv_v3.py` | Generates the third version of the SystemVerilog bridge between protocol counters and the semantic model. |
| `semantic_frontend/tools/dce_generated_decode_sv.py` | Removes unused logic from generated SystemVerilog decoders. |
| `semantic_frontend/tools/emit_dedicated_event_storage_opt_sv.py` | Exports the storage-optimized event model as SystemVerilog for subsequent stages. |
| `semantic_frontend/tools/factor_shift_clear_recurrence_sv.py` | Factors shift and clear expressions to find implementations that may use fewer cells. |
| `semantic_frontend/tools/map_tr1um_structural_generic.py` | Maps logic to a structural network of TR-1um standard cells. |
| `semantic_frontend/tools/map_tr1um_structural_sv.py` | Runs the historical structural mapper through the Rust command `map-tr1um-structural-sv`. |
| `semantic_frontend/tools/map_tr1um_structural_sv_v2.py` | Runs the historical structural mapper through the Rust command `map-tr1um-structural-sv-v2`. |
| `semantic_frontend/tools/map_tr1um_structural_sv_v3.py` | Runs the historical structural mapper through the Rust command `map-tr1um-structural-sv-v3`. |
| `semantic_frontend/tools/materialize_complete_with_storage_plan.py` | Expands the storage plan and abstract relations into a complete representation of state updates. |
| `semantic_frontend/tools/materialize_corrected_dedicated_event.py` | Expands the corrected event relation into concrete transitions. |
| `semantic_frontend/tools/minimize_corrected_dedicated_event_guards.py` | Simplifies the conditions for corrected events while preserving their behavior. |
| `semantic_frontend/tools/minimize_dedicated_event_expressions.py` | Simplifies event expressions while preserving their behavior. |
| `semantic_frontend/tools/promote_corrected_dedicated_event_relation.py` | Makes the verified, corrected event relation the reference for the next stage. |
| `semantic_frontend/tools/recover_scheduler_template.py` | Recovers a scheduler template from the semantic model. |
| `semantic_frontend/tools/run_bio2rtl_production.py` | Runs analysis, transformation and verification in sequence, identifying stages by their input content. |
| `semantic_frontend/tools/run_dedicated_event_directed_model.py` | Drives the event model with known test sequences for directed tests and history and storage proofs. |
| `semantic_frontend/tools/verify_corrected_abstract_storage.py` | Checks the corrected storage model against the original state relations. |
| `semantic_frontend/tools/verify_corrected_guard_minimization.py` | Checks that simplified event conditions preserve the original behavior. |
| `semantic_frontend/tools/verify_correlated_group_candidate.py` | Checks the candidate encoding for correlated state groups against the original model. |
| `semantic_frontend/tools/verify_dedicated_event_expression_minimization.py` | Checks that simplified event expressions preserve the original behavior. |
| `semantic_frontend/tools/verify_derived47_candidate.py` | Checks the `derived47` candidate against the reference model. |
| `semantic_frontend/tools/verify_history_coalesced_sv.py` | Checks the generated SystemVerilog that shares stored history. |
| `semantic_frontend/tools/verify_history_coalescing_model.py` | Verifies the model used to combine stored histories. |
| `semantic_frontend/tools/verify_jointctrl_cached.py` | Checks the cached joint control model against the original behavior. |
| `semantic_frontend/tools/verify_structural_netlist_equivalence.py` | Checks the structural netlist for equivalence with the reference model. |
| `semantic_frontend/tools/verify_structural_strict.py` | Checks that the netlist satisfies the strict structural requirements. |

## Technology / physical support (`technology/`)
| File | Role |
|---|---|
| `technology/control_encoding_plan_cache_v1.json` | Stores verified control-state encodings for reuse when the contents match. |
| `technology/neutral_comb_output_binding_cache_v1.json` | Caches protocol-independent bindings for combinational outputs. |
| `technology/neutral_component_contract_cache_v1.json` | Retains version 1 of the component contract cache for compatibility. |
| `technology/neutral_component_contract_cache_v2.json` | Stores version 2 of the component contract cache. |
| `technology/neutral_component_contract_cache_v3.json` | Stores the current version 3 component contracts. |
| `technology/neutral_direct_state_interface_binding_cache_v1.json` | Caches bindings between directly represented state and physical interfaces. |
| `technology/neutral_event_interface_binding_cache_v1.json` | Caches bindings between event signals and physical interfaces. |
| `technology/neutral_interface_binding_cache_v1.json` | Caches common bindings between components and interfaces. |
| `technology/neutral_load_hold_bank_binding_cache_v1.json` | Caches interface bindings for register banks with load and hold operations. |
| `technology/neutral_primitive_recipes_v1.json` | Defines protocol-independent implementations of counters, registers and logic primitives. |
| `technology/neutral_shared_counter_interface_binding_cache_v1.json` | Caches interface bindings for shared counters. |
| `technology/neutral_shift_interface_binding_cache_v1.json` | Caches interface bindings for shift registers and serializers. |
| `technology/physical_realization_policy.json` | Specifies allowed clock and polarity choices for TR-1um implementations. |
| `technology/support_recipes_v1.json` | Defines full-chip support circuits for power-on reset, inputs, open-drain outputs and bidirectional GPIO. |
| `technology/tr1um_cell_area.json` | Lists TR-1um cell areas used to compare mapping costs. |
| `technology/tr1um_cell_spice_pins.json` | Defines SPICE pin names and pin order for TR-1um standard cells. |
| `technology/tr1um_component_recipe_cache_v1.json` | Stores verified implementations of components using TR-1um cells. |
| `technology/tr1um_hand_support_v1/gpio_io.sch` | Hand-drawn TR-1um interface circuit for bidirectional and push-pull GPIO. |
| `technology/tr1um_hand_support_v1/gpio_io.sym` | Xschem symbol for placing `gpio_io.sch` in the full-chip schematic. |
| `technology/tr1um_hand_support_v1/por.sch` | Hand-drawn TR-1um power-on reset circuit. |
| `technology/tr1um_hand_support_v1/por.sym` | Xschem symbol for placing `por.sch` in the full-chip schematic. |
| `technology/tr1um_hand_support_v1/sda_io.sch` | Hand-drawn TR-1um interface with an open-drain output and an input buffer. |
| `technology/tr1um_hand_support_v1/sda_io.sym` | Xschem symbol for placing `sda_io.sch` in the full-chip schematic. |
| `technology/tr1um_xschem_symbol_geometry.json` | Lists TR-1um symbol dimensions and pin positions for routing wires in Xschem. |

## User and CI helper tools (`tools/`)
| File | Role |
|---|---|
| `tools/generate_i2c_electrical_benchmark.py` | Generates an Xschem electrical testbench and expected results for a built I²C chip. |
| `tools/run_bio_sim_example.py` | Compiles the bundled C sources to `.dis` listings with bio-sim, then runs the bio2rtl checks and builds. |
| `tools/test_example_signals.py` | Checks the signal sequences of the generated examples and the results of directed I²C transactions. |
| `tools/setup_bio2rtl_env.sh` | Prepares a Python virtual environment, bio2rtl, ziglang, RISC-V objdump and bio-sim on Ubuntu under WSL for the original examples. |
| `tools/test_generic_pass_manager.py` | Checks that the pass manager handles PASS, N/A and FAIL correctly for optional optimizations. |

