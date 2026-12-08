# Baochip Hackathon submission / 提出版の結果と引継ぎ

The two report directories contain the JSON and self-contained HTML from the release runs. To regenerate the complete synthesis, routing, bitstream and TR-1um directories, follow the shared command sheet. Hardware observations can be updated independently. 両レポートは再実行したCLIの出力。回路とビットストリームの再生成、実機報告の追記手順は共通手順書に記載する。[Commands / 手順](../FPGA_REPRODUCTION.md)

The regression manifest records verdicts per program, target and load contract, measured cell counts, hashes and scope. Developer evidence from before the RC is in the baseline directory. 検査範囲と実測の有無は各レポートを参照。判定不能・起動反例を過去の記録に保持する。[Baseline / 基準](../baseline/hackathon-qualification.json)

## FPGA demonstration / FPGA移植の実証

The submission uses the ULX3S ECP5 85K (LFE5U-85F-6BG381C). Both machine-code inputs produced portable SystemVerilog, a TR-1um circuit and a routed ULX3S bitstream. The core can be reused on another target after configuring the wrapper, pins, clock and electrical constraints and validating the result with that target’s tools. 提出版のFPGAはULX3S。両設計で機械語から機能RTL、TR-1um回路、配置配線済みのビットストリームを生成した。他のFPGAへの移植には対象品種・基板に合わせた設定と検証を要する。

| Program | Final report | ULX3S resources | Hardware observation / 実機 |
|---|---|---|---|
| Clock Divider | [JSON](divider/report.json) · [HTML](divider/report.html) | 3 LUT4, 3 FF, 0 BRAM | PASS · Owner confirmed operation with Dabao. 書込みファイルと数値実測は未報告。 |
| I²C GPIO Expander | [JSON](i2c/report.json) · [HTML](i2c/report.html) | 165 LUT4, 49 FF, 0 BRAM | NOT_TESTED · 実機試験は未実施。 |

The 568.83 MHz and 184.88 MHz values are routed register-to-register estimates under the divider’s 1 MHz input constraint and the expander’s 25 MHz board clock. The expander pad simulation exercised 40 offsets at each of 100 and 400 kHz. これらは配置配線ツールの解析値と有限シミュレーション結果であり、外部端子の実測限界は未確認。

## Submission handoff / 提出準備への引継ぎ

- Use the two HTML reports for offline viewing and the corresponding JSON for the underlying results. `boards` contains the ULX3S run. `candidates` evaluates 11 semiconductor options, including AMD FPGA parts, against the product requirements. 提出に使う実装結果は `boards`、半導体の選定結果は `candidates` を参照する。
- The release criterion for the hardware demonstration was the owner's functional confirmation of the ULX3S divider. I²C hardware testing is optional. Arty A7 is outside the submission scope. Its XDC, Tcl, wrapper, pad simulation and xc7-family synthesis records remain available in the development history at `4e2224f`. Target routing, bitstream generation and hardware operation on Arty are untested. Artyの記録は将来の開発用。提出や再現にVivadoは不要。
- Start from the final local commit on `feat/hackathon-2026` or its source archive and verify the accompanying SHA-256. Follow the command sheet to regenerate `core.sv`, `ulx3s-85/top.bit` and `tr1um/` for each design. 公開前の引継ぎには最終コミット、ソースアーカイブと同名の `.sha256`、この2件のレポートを使用する。[Build and bench commands / 再現・実機手順](../FPGA_REPRODUCTION.md)

## Replay and capture / 再検証

Run `python3 tests/deploy/verify_reproduction.py RUN1 RUN2` after generating two ULX3S deployments with the same tool versions. This test checks every final JSON value, the JSON embedded in HTML, the actual bitstream, executable and core hashes, TR-1um costs with and without support, routing results and proof scopes. Python is optional for readers wishing to rerun the independent checks. ソースから独立に生成した二つのディレクトリを引数に指定する。検証スクリプトは実行時の回路生成には使用しない。

The development regressions use `cargo test --all-features --all-targets --locked`, `cargo fmt --all -- --check`, `cargo clippy --all-features --all-targets --locked -- -D warnings`, `make release-regression`, `tests/wide/`, `tests/timing/` and the reference/composition scripts in `tools/bio_reference/`. The workflow specifies the full external reference/tool setup. 完全な開発回帰の参照環境・実行順はワークフローに記載。実機待ちの項目は回帰証明のPASSを引き継がない。[Legacy proof workflow](../../.github/workflows/bio-pin-equivalence.yml)

The per-program evidence manifest lists both load contracts, the timed and C variants, cycle proofs, timing results and TR-1um costs. The compressed archive contains the checkers' original result JSON and resource records. 各ロード方式の判定、面積、実行資源と元の結果を照合できる。[Results / 検証結果](qualification.json) · [Checker outputs / 証明器の判定](proof-results.tar.xz)
