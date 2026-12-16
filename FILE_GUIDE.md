# bio2rtl repository file guide

[日本語](FILE_GUIDE_ja.md) · [Submission guide](README.md) · [Windows and WSL](docs/SETUP_en.md) · [CLI](docs/CLI.md)

## Baochip Hackathon 2026

[Counter demo video](https://www.youtube.com/watch?v=G8dgRv0rvxQ) · [Hardware results for both demos](docs/VERIFICATION.md)

Start with [the counter](examples/counter_capture_8bit/) or [serial PDM](examples/serial_pdm_8bit/). The paths in this table are relative to either example directory.

| Task | Files |
|---|---|
| Find the C source used for the walkthrough | `bio_sim/main.c` |
| Inspect the assembly source and BIO image | `program.S`, `program.dis`, `program.bin` |
| Compare discrete IC and MCU options | `report/report.html`, `report/architecture.svg`, `report/report.json`, `wiring.md` |
| [Build the verified Dabao console](README.md#xous-console) | [Build record and input requirements](examples/dabao-console/README.md), [three UF2 hashes](examples/dabao-console/SHA256SUMS.demo) |
| Find the ULX3S signal connections and pin assignments | `project.toml` (signals), `fpga/pins.lpf` (physical pins) |
| Inspect the assembly build | `fpga/core.sv`, `fpga/top.bit`, `fpga/route.json` |
| Inspect the counter built from C | `fpga/from-c/counter.bit`, `fpga/from-c/route.json` |
| Inspect the TR-1um circuit and timing proof | `asic/xschem/`, `asic/time-proof.json` |

The [FPGA walkthrough](README.md#demo-fpga) generates `core.sv` from the C build of `counter.dis` with the demo’s `project.toml`. See the [project configuration guide](docs/TOML.md) for explicit clock and timing requirements. [Report tests](docs/report-design/corrections/README.md) and [preflight checks](docs/practical/preflight.md) document separate stages.

The Rust CLI uses [src/spec](src/spec/) for component selection and [src/deploy](src/deploy/) for RTL deployment. The tables below also list legacy Python files for older projects. The two demos use the Rust CLI.

## GitHub / CI
| File | Role |
|---|---|
| `.github/workflows/smoke.yml` | Builds and checks the Rust CLI, compatibility launcher and example circuits. |

## Repository root / production entry points
| File | Role |
|---|---|
| `.gitignore` | Repository/build file: .gitignore. |
| `CHANGELOG.md` | Repository/build file: CHANGELOG.md. |
| `FILE_GUIDE.md` | English guide to the demos and repository layout. |
| `FILE_GUIDE_ja.md` | Japanese guide to the demos and repository layout. |
| `LICENSE` | Repository/build file: LICENSE. |
| `Makefile` | Repository/build file: Makefile. |
| `README.md` | English instructions for the counter and serial PDM demos. |
| `README_ja.md` | Japanese README. |
| `RELEASE_NOTES.md` | Repository/build file: RELEASE_NOTES.md. |
| `generate_architecture_certificates.py` | Repository/build file: generate_architecture_certificates.py. |
| `generate_stage6_core_certificates.py` | Repository/build file: generate_stage6_core_certificates.py. |
| `generate_stage7_dynamic_certificates.py` | Repository/build file: generate_stage7_dynamic_certificates.py. |
| `generate_storage_relations_certificate.py` | Repository/build file: generate_storage_relations_certificate.py. |
| `pyproject.toml` | Repository/build file: pyproject.toml. |
| `recover_seedless_architecture.py` | Repository/build file: recover_seedless_architecture.py. |
| `requirements.txt` | Repository/build file: requirements.txt. |
| `run_compiler.py` | Production orchestrator: semantic frontend, architecture recovery, TR-1um mapping and schematic generation. |
| `run_semantic_frontend.py` | Runs the isolated low-level semantic frontend and publishes canonical semantic artifacts. |
| `verify_generic_core.py` | Repository/build file: verify_generic_core.py. |
| `verify_generic_fullchip.py` | Repository/build file: verify_generic_fullchip.py. |

## Public compiler package (`bio2rtl/`)
| File | Role |
|---|---|
| `bio2rtl/__init__.py` | Root compiler module for   init  . See the Japanese guide for the detailed role. |
| `bio2rtl/__main__.py` | Root compiler module for   main  . See the Japanese guide for the detailed role. |
| `bio2rtl/boolean_contract.py` | Root compiler module for boolean contract. See the Japanese guide for the detailed role. |
| `bio2rtl/boolean_mapper.py` | Root compiler module for boolean mapper. See the Japanese guide for the detailed role. |
| `bio2rtl/cli.py` | Python compatibility entry point for older workflows. |
| `bio2rtl/generic_fullchip_export.py` | Binds POR and electrical I/O support recipes and emits the full-chip hierarchy; fallback core views reference the real `TR-1um_5_stdcell` library. |
| `bio2rtl/global_semantic_mapper.py` | Root compiler module for global semantic mapper. See the Japanese guide for the detailed role. |
| `bio2rtl/semantic_liveness.py` | Computes the live combinational dependency cone and prunes physically unobservable semantic roles before mapping. |
| `bio2rtl/global_semantic_proof.py` | Root compiler module for global semantic proof. See the Japanese guide for the detailed role. |
| `bio2rtl/legal_product_schema.py` | Root compiler module for legal product schema. See the Japanese guide for the detailed role. |
| `bio2rtl/legal_role_synthesis.py` | Root compiler module for legal role synthesis. See the Japanese guide for the detailed role. |
| `bio2rtl/load_hold_discovery.py` | Root compiler module for load hold discovery. See the Japanese guide for the detailed role. |
| `bio2rtl/routed_xschem_export.py` | Creates the canonical routing-aware Xschem core view. |
| `bio2rtl/natural_storage_contracts.py` | Root compiler module for natural storage contracts. See the Japanese guide for the detailed role. |
| `bio2rtl/neutral_bindings.py` | Root compiler module for neutral bindings. See the Japanese guide for the detailed role. |
| `bio2rtl/neutral_graph.py` | Root compiler module for neutral graph. See the Japanese guide for the detailed role. |
| `bio2rtl/no_cert_phase40_mapper.py` | Root compiler module for no cert phase40 mapper. See the Japanese guide for the detailed role. |
| `bio2rtl/observation_projection.py` | Root compiler module for observation projection. See the Japanese guide for the detailed role. |
| `bio2rtl/observation_tx_discovery.py` | Root compiler module for observation tx discovery. See the Japanese guide for the detailed role. |
| `bio2rtl/pass_manager.py` | Root compiler module for pass manager. See the Japanese guide for the detailed role. |
| `bio2rtl/phase40_direct_lowering.py` | Root compiler module for phase40 direct lowering. See the Japanese guide for the detailed role. |
| `bio2rtl/physical_interface.py` | Root compiler module for physical interface. See the Japanese guide for the detailed role. |
| `bio2rtl/physical_ir.py` | Root compiler module for physical ir. See the Japanese guide for the detailed role. |
| `bio2rtl/post_architecture_maturation.py` | Root compiler module for post architecture maturation. See the Japanese guide for the detailed role. |
| `bio2rtl/predicate_projection.py` | Root compiler module for predicate projection. See the Japanese guide for the detailed role. |
| `bio2rtl/project_inputs.py` | Root compiler module for project inputs. See the Japanese guide for the detailed role. |
| `bio2rtl/proof_bitset.py` | Root compiler module for proof bitset. See the Japanese guide for the detailed role. |
| `bio2rtl/recipe_keys.py` | Root compiler module for recipe keys. See the Japanese guide for the detailed role. |
| `bio2rtl/recover_seedless.py` | Root compiler module for recover seedless. See the Japanese guide for the detailed role. |
| `bio2rtl/semantic_component_manifest.py` | Root compiler module for semantic component manifest. See the Japanese guide for the detailed role. |
| `bio2rtl/semantic_contracts.py` | Root compiler module for semantic contracts. See the Japanese guide for the detailed role. |
| `bio2rtl/semantic_projection.py` | Root compiler module for semantic projection. See the Japanese guide for the detailed role. |
| `bio2rtl/stage6_generic_certificates.py` | Root compiler module for stage6 generic certificates. See the Japanese guide for the detailed role. |
| `bio2rtl/tr1um_declarative_mapper.py` | Current production mapper from Dedicated Hardware IR to TR-1um standard cells. |
| `bio2rtl/truth_minimize.py` | Root compiler module for truth minimize. See the Japanese guide for the detailed role. |
| `bio2rtl/xschem_export.py` | Emits core SPICE and intermediate Xschem data; temporary generated cell symbols are not retained in final user-facing output. |

## Documentation (`docs/`)
| File | Role |
|---|---|
| `docs/CLI.md` | Documentation: CLI. |
| `docs/I2C_ELECTRICAL_TEST.md` | Documentation: I2C ELECTRICAL TEST. |
| `docs/SETUP_en.md` · `docs/SETUP.md` | Windows and WSL setup in English and Japanese. |
| `docs/TOML.md` | Documentation: TOML. |
| `docs/VERIFICATION.md` | Documentation: VERIFICATION. |
| `docs/XSCHEM_OUTPUTS.md` | Documentation: XSCHEM OUTPUTS. |

## Examples and references (`examples/`)
| File | Role |
|---|---|
| `examples/BIO_SIM_SOURCES.md` | Example asset for BIO_SIM_SOURCES.md: BIO_SIM_SOURCES.md. |
| `examples/set_after_3_rises/README.md` | Example asset for set_after_3_rises: README.md. |
| `examples/set_after_3_rises/bio2rtl.toml` | Example asset for set_after_3_rises: bio2rtl.toml. |
| `examples/set_after_3_rises/bio_sim/main.c` | Example asset for set_after_3_rises: main.c. |
| `examples/set_after_3_rises/set_after_3_rises.dis` | Example asset for set_after_3_rises: set_after_3_rises.dis. |
| `examples/i2c_gpio_2bit/README.md` | Example asset for i2c_gpio_2bit: README.md. |
| `examples/i2c_gpio_2bit/bio2rtl.toml` | Example asset for i2c_gpio_2bit: bio2rtl.toml. |
| `examples/i2c_gpio_2bit/bio_sim/main.c` | Example asset for i2c_gpio_2bit: main.c. |
| `examples/i2c_gpio_2bit/i2c-gpio-hw.dis` | Example asset for i2c_gpio_2bit: i2c-gpio-hw.dis. |
| `examples/i2c_gpio_2bit/reference/i2c_electrical_benchmark_expected.json` | Example asset for i2c_gpio_2bit: i2c_electrical_benchmark_expected.json. |
| `examples/i2c_gpio_2bit/reference/i2c_gpio_2bit_fullchip.sym` | Example asset for i2c_gpio_2bit: i2c_gpio_2bit_fullchip.sym. |
| `examples/i2c_gpio_2bit/reference/i2c_gpio_2bit_i2c_benchmark.sch` | Example asset for i2c_gpio_2bit: i2c_gpio_2bit_i2c_benchmark.sch. |
| `examples/i2c_gpio_2bit/reference/manual_layout_122/i2c_gpio_core.sch` | Example asset for i2c_gpio_2bit: i2c_gpio_core.sch. |
| `examples/i2c_gpio_2bit/reference/manual_layout_122/i2c_gpio_core.sym` | Example asset for i2c_gpio_2bit: i2c_gpio_core.sym. |
| `examples/i2c_gpio_2bit/reference/manual_layout_122/i2c_gpio_fullchip.sch` | Example asset for i2c_gpio_2bit: i2c_gpio_fullchip.sch. |
| `examples/clock_divider_by4/README.md` | Example asset for clock_divider_by4: README.md. |
| `examples/clock_divider_by4/bio2rtl.toml` | Example asset for clock_divider_by4: bio2rtl.toml. |
| `examples/clock_divider_by4/bio_sim/main.c` | Example asset for clock_divider_by4: main.c. |
| `examples/clock_divider_by4/clock_divider_by4.dis` | Example asset for clock_divider_by4: clock_divider_by4.dis. |
| `examples/serial_pattern_1101/README.md` | Example asset for serial_pattern_1101: README.md. |
| `examples/serial_pattern_1101/bio2rtl.toml` | Example asset for serial_pattern_1101: bio2rtl.toml. |
| `examples/serial_pattern_1101/bio_sim/main.c` | Example asset for serial_pattern_1101: main.c. |
| `examples/serial_pattern_1101/serial_pattern_1101.dis` | Example asset for serial_pattern_1101: serial_pattern_1101.dis. |
| `examples/clock_divider_by4_75pct/README.md` | Example asset for clock_divider_by4_75pct: README.md. |
| `examples/clock_divider_by4_75pct/bio2rtl.toml` | Example asset for clock_divider_by4_75pct: bio2rtl.toml. |
| `examples/clock_divider_by4_75pct/bio_sim/main.c` | Example asset for clock_divider_by4_75pct: main.c. |
| `examples/clock_divider_by4_75pct/clock_divider_by4_75pct.dis` | Example asset for clock_divider_by4_75pct: clock_divider_by4_75pct.dis. |

## Low-level semantic engine

The Rust implementation starts in `src/cli.rs` for instruction and state analysis, `src/edge_model/frontend.rs` for the standalone compiler and diagnostics, and `src/production/` for the staged build. The `semantic_frontend/bio2rtl/` directory provides the historical Python CLI and the data classes returned by its analysis API. The fixed Python engine used for differential tests is available at commit `dfd4404`.

## Production semantic pipeline tools (`semantic_frontend/tools/`)
| File | Role |
|---|---|
| `semantic_frontend/tools/analyze_behavioral_control_quotient.py` | Production semantic-pipeline helper for analyze behavioral control quotient; not a normal user entry point. |
| `semantic_frontend/tools/analyze_corrected_abstract_storage.py` | Production semantic-pipeline helper for analyze corrected abstract storage; not a normal user entry point. |
| `semantic_frontend/tools/analyze_correlated_state_groups.py` | Production semantic-pipeline helper for analyze correlated state groups; not a normal user entry point. |
| `semantic_frontend/tools/analyze_dedicated_event_derived_state_parallel.py` | Production semantic-pipeline helper for analyze dedicated event derived state parallel; not a normal user entry point. |
| `semantic_frontend/tools/analyze_full_boolean_sv_resub.py` | Runs the Rust Boolean resubstitution analysis to find single-cell replacements. |
| `semantic_frontend/tools/analyze_history_coalescing.py` | Production semantic-pipeline helper for analyze history coalescing; not a normal user entry point. |
| `semantic_frontend/tools/analyze_joint_control_domain.py` | Production semantic-pipeline helper for analyze joint control domain; not a normal user entry point. |
| `semantic_frontend/tools/analyze_observation_local_packed_bit_specialization.py` | Production semantic-pipeline helper for analyze observation local packed bit specialization; not a normal user entry point. |
| `semantic_frontend/tools/analyze_observation_local_packed_bit_specialization_v2.py` | Production semantic-pipeline helper for analyze observation local packed bit specialization v2; not a normal user entry point. |
| `semantic_frontend/tools/analyze_observation_local_state_specialization.py` | Production semantic-pipeline helper for analyze observation local state specialization; not a normal user entry point. |
| `semantic_frontend/tools/analyze_observation_storage_projection_v2.py` | Production semantic-pipeline helper for analyze observation storage projection v2; not a normal user entry point. |
| `semantic_frontend/tools/analyze_phase_local_state_elision.py` | Production semantic-pipeline helper for analyze phase local state elision; not a normal user entry point. |
| `semantic_frontend/tools/analyze_phase_local_state_elision_v2.py` | Production semantic-pipeline helper for analyze phase local state elision v2; not a normal user entry point. |
| `semantic_frontend/tools/analyze_protocol_counter_ownership.py` | Production semantic-pipeline helper for analyze protocol counter ownership; not a normal user entry point. |
| `semantic_frontend/tools/analyze_protocol_counter_ownership_generic.py` | Production semantic-pipeline helper for analyze protocol counter ownership generic; not a normal user entry point. |
| `semantic_frontend/tools/analyze_register_bit_liveness.py` | Production semantic-pipeline helper for analyze register bit liveness; not a normal user entry point. |
| `semantic_frontend/tools/annotate_corrected_abstract_storage.py` | Production semantic-pipeline helper for annotate corrected abstract storage; not a normal user entry point. |
| `semantic_frontend/tools/build_behavioral_direct_table.py` | Production semantic-pipeline helper for build behavioral direct table; not a normal user entry point. |
| `semantic_frontend/tools/build_correlated_group_encoded_sv.py` | Production semantic-pipeline helper for build correlated group encoded sv; not a normal user entry point. |
| `semantic_frontend/tools/build_dead_high_bit_elided_sv.py` | Production semantic-pipeline helper for build dead high bit elided sv; not a normal user entry point. |
| `semantic_frontend/tools/build_derived47_candidate.py` | Production semantic-pipeline helper for build derived47 candidate; not a normal user entry point. |
| `semantic_frontend/tools/build_history_coalesced_sv.py` | Production semantic-pipeline helper for build history coalesced sv; not a normal user entry point. |
| `semantic_frontend/tools/build_jointctrl_cached.py` | Production semantic-pipeline helper for build jointctrl cached; not a normal user entry point. |
| `semantic_frontend/tools/build_legal_qualified_edge_product.py` | Production semantic-pipeline helper for build legal qualified edge product; not a normal user entry point. |
| `semantic_frontend/tools/build_observation_local_packed_bit_specialized_sv.py` | Production semantic-pipeline helper for build observation local packed bit specialized sv; not a normal user entry point. |
| `semantic_frontend/tools/build_observation_local_state_specialized_sv.py` | Production semantic-pipeline helper for build observation local state specialized sv; not a normal user entry point. |
| `semantic_frontend/tools/build_observation_storage_projected_sv.py` | Production semantic-pipeline helper for build observation storage projected sv; not a normal user entry point. |
| `semantic_frontend/tools/build_packedmask_storage_candidate.py` | Production semantic-pipeline helper for build packedmask storage candidate; not a normal user entry point. |
| `semantic_frontend/tools/build_phase_local_state_elided_sv.py` | Production semantic-pipeline helper for build phase local state elided sv; not a normal user entry point. |
| `semantic_frontend/tools/build_protocol_counter_semantic_bridge_sv_v3.py` | Production semantic-pipeline helper for build protocol counter semantic bridge sv v3; not a normal user entry point. |
| `semantic_frontend/tools/dce_generated_decode_sv.py` | Production semantic-pipeline helper for dce generated decode sv; not a normal user entry point. |
| `semantic_frontend/tools/emit_dedicated_event_storage_opt_sv.py` | Production semantic-pipeline helper for emit dedicated event storage opt sv; not a normal user entry point. |
| `semantic_frontend/tools/factor_shift_clear_recurrence_sv.py` | Production semantic-pipeline helper for factor shift clear recurrence sv; not a normal user entry point. |
| `semantic_frontend/tools/map_tr1um_structural_generic.py` | Production semantic-pipeline helper for map tr1um structural generic; not a normal user entry point. |
| `semantic_frontend/tools/map_tr1um_structural_sv.py` | Runs the historical structural mapper through the Rust command `map-tr1um-structural-sv`. |
| `semantic_frontend/tools/map_tr1um_structural_sv_v2.py` | Runs the historical structural mapper through the Rust command `map-tr1um-structural-sv-v2`. |
| `semantic_frontend/tools/map_tr1um_structural_sv_v3.py` | Runs the historical structural mapper through the Rust command `map-tr1um-structural-sv-v3`. |
| `semantic_frontend/tools/materialize_complete_with_storage_plan.py` | Production semantic-pipeline helper for materialize complete with storage plan; not a normal user entry point. |
| `semantic_frontend/tools/materialize_corrected_dedicated_event.py` | Production semantic-pipeline helper for materialize corrected dedicated event; not a normal user entry point. |
| `semantic_frontend/tools/minimize_corrected_dedicated_event_guards.py` | Production semantic-pipeline helper for minimize corrected dedicated event guards; not a normal user entry point. |
| `semantic_frontend/tools/minimize_dedicated_event_expressions.py` | Production semantic-pipeline helper for minimize dedicated event expressions; not a normal user entry point. |
| `semantic_frontend/tools/promote_corrected_dedicated_event_relation.py` | Production semantic-pipeline helper for promote corrected dedicated event relation; not a normal user entry point. |
| `semantic_frontend/tools/recover_scheduler_template.py` | Production semantic-pipeline helper for recover scheduler template; not a normal user entry point. |
| `semantic_frontend/tools/run_bio2rtl_production.py` | Production stage runner for the low-level semantic frontend. |
| `semantic_frontend/tools/run_dedicated_event_directed_model.py` | Production semantic-pipeline helper for run dedicated event directed model; not a normal user entry point. |
| `semantic_frontend/tools/verify_corrected_abstract_storage.py` | Production semantic-pipeline helper for verify corrected abstract storage; not a normal user entry point. |
| `semantic_frontend/tools/verify_corrected_guard_minimization.py` | Production semantic-pipeline helper for verify corrected guard minimization; not a normal user entry point. |
| `semantic_frontend/tools/verify_correlated_group_candidate.py` | Production semantic-pipeline helper for verify correlated group candidate; not a normal user entry point. |
| `semantic_frontend/tools/verify_dedicated_event_expression_minimization.py` | Production semantic-pipeline helper for verify dedicated event expression minimization; not a normal user entry point. |
| `semantic_frontend/tools/verify_derived47_candidate.py` | Production semantic-pipeline helper for verify derived47 candidate; not a normal user entry point. |
| `semantic_frontend/tools/verify_history_coalesced_sv.py` | Production semantic-pipeline helper for verify history coalesced sv; not a normal user entry point. |
| `semantic_frontend/tools/verify_history_coalescing_model.py` | Production semantic-pipeline helper for verify history coalescing model; not a normal user entry point. |
| `semantic_frontend/tools/verify_jointctrl_cached.py` | Production semantic-pipeline helper for verify jointctrl cached; not a normal user entry point. |
| `semantic_frontend/tools/verify_structural_netlist_equivalence.py` | Production semantic-pipeline helper for verify structural netlist equivalence; not a normal user entry point. |
| `semantic_frontend/tools/verify_structural_strict.py` | Production semantic-pipeline helper for verify structural strict; not a normal user entry point. |

## Technology / physical support (`technology/`)
| File | Role |
|---|---|
| `technology/control_encoding_plan_cache_v1.json` | Technology/mapping/support data: control_encoding_plan_cache_v1.json. |
| `technology/neutral_comb_output_binding_cache_v1.json` | Technology/mapping/support data: neutral_comb_output_binding_cache_v1.json. |
| `technology/neutral_component_contract_cache_v1.json` | Technology/mapping/support data: neutral_component_contract_cache_v1.json. |
| `technology/neutral_component_contract_cache_v2.json` | Technology/mapping/support data: neutral_component_contract_cache_v2.json. |
| `technology/neutral_component_contract_cache_v3.json` | Technology/mapping/support data: neutral_component_contract_cache_v3.json. |
| `technology/neutral_direct_state_interface_binding_cache_v1.json` | Technology/mapping/support data: neutral_direct_state_interface_binding_cache_v1.json. |
| `technology/neutral_event_interface_binding_cache_v1.json` | Technology/mapping/support data: neutral_event_interface_binding_cache_v1.json. |
| `technology/neutral_interface_binding_cache_v1.json` | Technology/mapping/support data: neutral_interface_binding_cache_v1.json. |
| `technology/neutral_load_hold_bank_binding_cache_v1.json` | Technology/mapping/support data: neutral_load_hold_bank_binding_cache_v1.json. |
| `technology/neutral_primitive_recipes_v1.json` | Technology/mapping/support data: neutral_primitive_recipes_v1.json. |
| `technology/neutral_shared_counter_interface_binding_cache_v1.json` | Technology/mapping/support data: neutral_shared_counter_interface_binding_cache_v1.json. |
| `technology/neutral_shift_interface_binding_cache_v1.json` | Technology/mapping/support data: neutral_shift_interface_binding_cache_v1.json. |
| `technology/physical_realization_policy.json` | Technology/mapping/support data: physical_realization_policy.json. |
| `technology/support_recipes_v1.json` | Technology/mapping/support data: support_recipes_v1.json. |
| `technology/tr1um_cell_area.json` | Technology/mapping/support data: tr1um_cell_area.json. |
| `technology/tr1um_cell_spice_pins.json` | Technology/mapping/support data: tr1um_cell_spice_pins.json. |
| `technology/tr1um_component_recipe_cache_v1.json` | Technology/mapping/support data: tr1um_component_recipe_cache_v1.json. |
| `technology/tr1um_hand_support_v1/gpio_io.sch` | Technology/mapping/support data: gpio_io.sch. |
| `technology/tr1um_hand_support_v1/gpio_io.sym` | Technology/mapping/support data: gpio_io.sym. |
| `technology/tr1um_hand_support_v1/por.sch` | Technology/mapping/support data: por.sch. |
| `technology/tr1um_hand_support_v1/por.sym` | Technology/mapping/support data: por.sym. |
| `technology/tr1um_hand_support_v1/sda_io.sch` | Technology/mapping/support data: sda_io.sch. |
| `technology/tr1um_hand_support_v1/sda_io.sym` | Technology/mapping/support data: sda_io.sym. |
| `technology/tr1um_xschem_symbol_geometry.json` | Technology/mapping/support data: tr1um_xschem_symbol_geometry.json. |

## User and CI helper tools (`tools/`)
| File | Role |
|---|---|
| `tools/generate_i2c_electrical_benchmark.py` | User/CI helper tool: generate_i2c_electrical_benchmark.py. |
| `tools/run_bio_sim_example.py` | User/CI helper tool: run_bio_sim_example.py. |
| `tools/test_example_signals.py` | Regression-check generated example signal sequences and I2C directed behavior. |
| `tools/setup_bio2rtl_env.sh` | User/CI helper tool: setup_bio2rtl_env.sh. |
| `tools/test_generic_pass_manager.py` | User/CI helper tool: test_generic_pass_manager.py. |

