# Changelog

## Unreleased

### Baochip hackathon technical history / 技術変更履歴

Dates follow the local Git history. The hackathon development baseline is the policy change at b3a8bd0. These dates describe development on this branch.

| Date | Revision or evidence | Work / 内容 |
|---|---|---|
| 2026-12-05 and 12-07 | 9262b27, b3a8bd0 | Before the change of direction: Rust production pipeline, TR-1um, five wide and three timed programs, two load contracts, eight verified optimized-C L3 conditions, cycle regressions. 移行前から存在した機能と証明。 |
| 2026-12-07 | cebf8cb | New portable FPGA deployment, board projects, ULX3S bitstreams, requirements and candidate selection. 新規のメーカー非依存FPGA経路と選定。 |
| 2026-12-07 | 195c654 | Compared two ULX3S board revisions and exercised I²C pad timing over different phases. 端子・信号・位相の検証を追加。 |
| 2026-12-07 | f3695cf | Improved product requirements, sourced device decisions and reporting of board timing. 要求・選定理由・タイミング表示を改善。 |
| 2026-12-07 | 1aa9b49 | Preserved repeated proofs, cell counts, bitstreams, tool evidence and the Dabao bench procedure. 証跡の保存と実機手順。 |
| 2026-12-08 | Owner report, recorded at 52a9e6c | ULX3S divider function confirmed with Dabao. Added artifact-bound records, report-only import and interface adaptation decisions. 利用者が分周器の動作を確認。実測値・実際のファイル照合は未報告。 |
| 2026-12-08 | d322cd8 | Added bilingual deployment and bench instructions and a portable source export. 日英の再現・実機手順と配布用ソース一式。 |
| 2026-12-08 | 2bceffa | Rebuilt portable RTL and both ULX3S bitstreams, verified independent JSON/HTML, and fixed cold-tool version provenance. Preserved unmeasured physical quantities. 初回・再実行のツール版を揃え、実測値と機能確認を別々に保存。 |
| 2026-12-08 | Final scope based on 4e2224f | ULX3S is the submission FPGA target. Both bitstreams and the owner’s divider result are retained. 提出対象をULX3Sに確定。I²C実機はNOT_TESTED。 |
| 2026-12-09 | bio2spec deployment reports | Each candidate now shows the required or used quantity, the device value and the decision for each criterion. The READMEs include worked chip comparisons and both FPGA and TR-1um examples. 選定結果に設計側と部品側の数値・比較条件・判定を併記し、日英のREADMEに実例を追加。 |
| After the hackathon | Deferred from b3a8bd0 | Wide L4, remaining C proof obligations including the stack store, and broader BIO coverage. 起動証明・Cの未解決条件・追加機能を延期。 |

## 1.2.1

- Emit one canonical routing-aware `*_core.sch` only; remove generated `*_manual.sch`, `*_core_phy.sch`, `*_core_phy.sym`, and `core_phy_placement.json`.
- Full-chip generation now requires the canonical core pin contract to match the resolved physical-support contract and fails closed instead of generating a fallback core view.
- Rename the routing audit to `routed_xschem_export_audit.json`.
- Decouple TR-1um core mapping from optional `[physical_support]`; core-only builds now complete without reading physical-support recipes and produce the same canonical core as the support-enabled build.
- Remove the stale `*_tb_template.sch` core-only verifier expectation; the documented `*_tb.sym` is the generated testbench interface artifact.
- Add an explicit release-regression target for the five bundled examples and mapped-signal/I2C checks.
- Correct the I2C proof-count documentation: the unchanged mapper/proof code reports 98,056 truth checks in each final proof JSON for the 122-cell snapshot.
- Restore the documented Python 3.10/3.11 compatibility by removing a Python 3.12-only f-string expression from an optional semantic-frontend transform; refresh GitHub Actions to Node 24-compatible action releases.

## 1.2.0

- Generic multi-output minimum-cover selection: evaluates equally minimal per-output covers jointly and adopts the smallest mapped shared-logic solution.
- Bundled I2C regression maps to 122 cells / 21 DFFR / 422,625.12 µm² with global and selected mapping proofs PASS.
- Routing-aware Xschem exporter now emits the canonical `*_core.sch`: grid10, explicit wires, no internal remote `lab_pin`, pin/wire clearance checks, M1-horizontal/M2-vertical intent, and outer-lane long vertical trunks.
- Added non-I2C release examples covering event-triggered output, divide-by-4 waveforms, and a fixed serial pattern.
- Python 3.10+ compatibility retained.
- Adopt Apache License 2.0 for the public repository; generated user designs are not forced under Apache-2.0 merely by using bio2rtl, while third-party IP terms remain separate.
- Document J-IMPACT name/logo use separately from the software license.
- Declare `networkx>=2.8` as a runtime dependency and clean the v1.2.0 implementation without changing regression outputs.
- Make every final generated TR-1um standard-cell schematic, including `*_core_phy.sch`, reference the real `TR-1um_5_stdcell` Xschem library; remove the last generated-symbol dependency from that fallback view.
- Remove root-user assumptions from generated PDK lookup: default to `$HOME/pdk/TR-1um`, accept both parent-style and direct `PDK_ROOT`, and use the same convention for Xschem and SPICE helpers.

## 1.1.2

- Support Python 3.10.
- Use stdlib `tomllib` on Python 3.11+ and `tomli` on Python 3.10.
- Declare conditional `tomli` dependency in `pyproject.toml`.
- Run GitHub Actions smoke tests on Python 3.10, 3.11, and 3.13.
- Improve direct-checkout error message when Python 3.10 is missing `tomli`.

## 1.1.1

Public/GitHub packaging release based on the frozen Generic Ver.1 B20 G15R2 core.

- user TOML contains only user-known BIO pin assignments
- automatic external-I/O type/binding inference
- CLI `init`, `check`, `build`, and `benchmark`
- `bio2rtl benchmark` generates the directed I2C Xschem electrical fixture
- GitHub-ready examples, docs, `.gitignore`, and smoke workflow
- compiler/mapping core remains the G15R2 frozen core
