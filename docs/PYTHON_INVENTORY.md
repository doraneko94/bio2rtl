# Pythonファイルの用途（移植後）

対象は af09715 の追跡ファイル133本。旧スクリプト名を使う回帰試験と公開CLIの呼び出しを維持する。回路生成・検証の実行本体はRust。APIにはPythonの値・例外・コールバックの変換、手動セル生成APIや式を組み立てる関数も含まれる。個別内部APIの互換性は今後の完了条件から外す。固定版の再現元は dfd4404c62a69fbb31668eb59855832d518548c9。

## 公開パッケージ・Rustプロセスとの通信（4本）

- `bio2rtl/__init__.py`
- `bio2rtl/__main__.py`
- `bio2rtl/cli.py`
- `bio2rtl/native_logic.py`

## 旧コンパイラAPIのオブジェクト変換・委譲（33本）

- `bio2rtl/boolean_contract.py`
- `bio2rtl/boolean_mapper.py`
- `bio2rtl/generic_fullchip_export.py`
- `bio2rtl/global_semantic_mapper.py`
- `bio2rtl/global_semantic_proof.py`
- `bio2rtl/legal_product_schema.py`
- `bio2rtl/legal_role_synthesis.py`
- `bio2rtl/load_hold_discovery.py`
- `bio2rtl/natural_storage_contracts.py`
- `bio2rtl/neutral_bindings.py`
- `bio2rtl/neutral_graph.py`
- `bio2rtl/no_cert_phase40_mapper.py`
- `bio2rtl/observation_projection.py`
- `bio2rtl/observation_tx_discovery.py`
- `bio2rtl/pass_manager.py`
- `bio2rtl/phase40_direct_lowering.py`
- `bio2rtl/physical_interface.py`
- `bio2rtl/physical_ir.py`
- `bio2rtl/post_architecture_maturation.py`
- `bio2rtl/predicate_projection.py`
- `bio2rtl/project_inputs.py`
- `bio2rtl/proof_bitset.py`
- `bio2rtl/recipe_keys.py`
- `bio2rtl/recover_seedless.py`
- `bio2rtl/routed_xschem_export.py`
- `bio2rtl/semantic_component_manifest.py`
- `bio2rtl/semantic_contracts.py`
- `bio2rtl/semantic_liveness.py`
- `bio2rtl/semantic_projection.py`
- `bio2rtl/stage6_generic_certificates.py`
- `bio2rtl/tr1um_declarative_mapper.py`
- `bio2rtl/truth_minimize.py`
- `bio2rtl/xschem_export.py`

## 旧CLI・補助コマンドの起動（11本）

- `generate_architecture_certificates.py`
- `generate_stage6_core_certificates.py`
- `generate_stage7_dynamic_certificates.py`
- `generate_storage_relations_certificate.py`
- `recover_seedless_architecture.py`
- `run_compiler.py`
- `run_semantic_frontend.py`
- `tools/generate_i2c_electrical_benchmark.py`
- `tools/run_bio_sim_example.py`
- `verify_generic_core.py`
- `verify_generic_fullchip.py`

## フロントエンド診断API・戻り値型・起動（14本）

- `semantic_frontend/bio2rtl/__init__.py`
- `semantic_frontend/bio2rtl/cli.py`
- `semantic_frontend/bio2rtl/dff_candidates.py`
- `semantic_frontend/bio2rtl/dff_width_infer.py`
- `semantic_frontend/bio2rtl/diagnostic_cli.py`
- `semantic_frontend/bio2rtl/final_state.py`
- `semantic_frontend/bio2rtl/ir.py`
- `semantic_frontend/bio2rtl/logical_state.py`
- `semantic_frontend/bio2rtl/loop_bound.py`
- `semantic_frontend/bio2rtl/observable_cone.py`
- `semantic_frontend/bio2rtl/semantic_boundary.py`
- `semantic_frontend/bio2rtl/ssa_opt.py`
- `semantic_frontend/bio2rtl/state_extract.py`
- `semantic_frontend/bio2rtl/state_ssa.py`

## 旧工程コマンドの起動・ディスパッチ（56本）

- `semantic_frontend/tools/_rust.py`
- `semantic_frontend/tools/analyze_behavioral_control_quotient.py`
- `semantic_frontend/tools/analyze_corrected_abstract_storage.py`
- `semantic_frontend/tools/analyze_correlated_state_groups.py`
- `semantic_frontend/tools/analyze_dedicated_event_derived_state_parallel.py`
- `semantic_frontend/tools/analyze_full_boolean_sv_resub.py`
- `semantic_frontend/tools/analyze_history_coalescing.py`
- `semantic_frontend/tools/analyze_joint_control_domain.py`
- `semantic_frontend/tools/analyze_observation_local_packed_bit_specialization.py`
- `semantic_frontend/tools/analyze_observation_local_packed_bit_specialization_v2.py`
- `semantic_frontend/tools/analyze_observation_local_state_specialization.py`
- `semantic_frontend/tools/analyze_observation_storage_projection_v2.py`
- `semantic_frontend/tools/analyze_phase_local_state_elision.py`
- `semantic_frontend/tools/analyze_phase_local_state_elision_v2.py`
- `semantic_frontend/tools/analyze_protocol_counter_ownership.py`
- `semantic_frontend/tools/analyze_protocol_counter_ownership_generic.py`
- `semantic_frontend/tools/analyze_register_bit_liveness.py`
- `semantic_frontend/tools/annotate_corrected_abstract_storage.py`
- `semantic_frontend/tools/build_behavioral_direct_table.py`
- `semantic_frontend/tools/build_correlated_group_encoded_sv.py`
- `semantic_frontend/tools/build_dead_high_bit_elided_sv.py`
- `semantic_frontend/tools/build_derived47_candidate.py`
- `semantic_frontend/tools/build_history_coalesced_sv.py`
- `semantic_frontend/tools/build_jointctrl_cached.py`
- `semantic_frontend/tools/build_legal_qualified_edge_product.py`
- `semantic_frontend/tools/build_observation_local_packed_bit_specialized_sv.py`
- `semantic_frontend/tools/build_observation_local_state_specialized_sv.py`
- `semantic_frontend/tools/build_observation_storage_projected_sv.py`
- `semantic_frontend/tools/build_packedmask_storage_candidate.py`
- `semantic_frontend/tools/build_phase_local_state_elided_sv.py`
- `semantic_frontend/tools/build_protocol_counter_semantic_bridge_sv_v3.py`
- `semantic_frontend/tools/dce_generated_decode_sv.py`
- `semantic_frontend/tools/emit_dedicated_event_storage_opt_sv.py`
- `semantic_frontend/tools/factor_shift_clear_recurrence_sv.py`
- `semantic_frontend/tools/map_tr1um_structural_generic.py`
- `semantic_frontend/tools/map_tr1um_structural_sv.py`
- `semantic_frontend/tools/map_tr1um_structural_sv_v2.py`
- `semantic_frontend/tools/map_tr1um_structural_sv_v3.py`
- `semantic_frontend/tools/materialize_complete_with_storage_plan.py`
- `semantic_frontend/tools/materialize_corrected_dedicated_event.py`
- `semantic_frontend/tools/minimize_corrected_dedicated_event_guards.py`
- `semantic_frontend/tools/minimize_dedicated_event_expressions.py`
- `semantic_frontend/tools/promote_corrected_dedicated_event_relation.py`
- `semantic_frontend/tools/recover_scheduler_template.py`
- `semantic_frontend/tools/run_bio2rtl_production.py`
- `semantic_frontend/tools/run_dedicated_event_directed_model.py`
- `semantic_frontend/tools/verify_corrected_abstract_storage.py`
- `semantic_frontend/tools/verify_corrected_guard_minimization.py`
- `semantic_frontend/tools/verify_correlated_group_candidate.py`
- `semantic_frontend/tools/verify_dedicated_event_expression_minimization.py`
- `semantic_frontend/tools/verify_derived47_candidate.py`
- `semantic_frontend/tools/verify_history_coalesced_sv.py`
- `semantic_frontend/tools/verify_history_coalescing_model.py`
- `semantic_frontend/tools/verify_jointctrl_cached.py`
- `semantic_frontend/tools/verify_structural_netlist_equivalence.py`
- `semantic_frontend/tools/verify_structural_strict.py`

## 回帰試験・固定版比較の起動（15本）

- `tools/compare_clock_bank_covers.py`
- `tools/run_release_test.py`
- `tools/test_example_signals.py`
- `tools/test_generic_pass_manager.py`
- `tools/test_gpio_o_support.py`
- `tools/test_rust_architecture.py`
- `tools/test_rust_behavioral.py`
- `tools/test_rust_dynamic.py`
- `tools/test_rust_interfaces.py`
- `tools/test_rust_joint_domain.py`
- `tools/test_rust_legal_product.py`
- `tools/test_rust_lowering.py`
- `tools/test_rust_phase_elision.py`
- `tools/test_rust_truth.py`
- `tools/test_truth_minimize.py`

通常経路の入口は `src/compiler.rs::compile_workspace`。旧APIの主な移植先は `src/logic_service.rs`、`src/physical_mapping/`、`src/boolean/`、`src/semantic_ssa/`。診断と比較の入口は `tools/lowering_parity/`、`tools/stage_parity/`、`tools/certificate_parity/`。
