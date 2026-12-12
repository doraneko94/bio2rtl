# サンプル境界を指定した回路生成

プロジェクトの `[clock].mode = "sample-equivalent"` と `[timing].quantum_sampled = true` で明示的に選ぶ。1サンプルを「同期済みのGPIOを1回取得し、全状態を同時更新し、直前の出力値と出力許可を公開する」と定義できるBIOを扱う。対象は、初期値が確定し、各周回のGPIO読取り直前に同じQuantum待機を1回だけ通るプログラム。設定例は [12ビット位置計数](../../tests/spec/acceptance/listings/position.dis) と [project TOML](position.toml)。

```sh
cargo build --release --locked
cli=target/release/bio2rtl
input=tests/spec/acceptance/listings/position.dis
config=docs/sample-deployment/position.toml

"$cli" spec "$input" -o build/position-spec
"$cli" deploy "$input" -c "$config" -o build/position-rtl
"$cli" deploy "$input" -c "$config" -o build/position-board --board ulx3s-85 --run-tools
"$cli" build "$input" -c "$config" --build-dir build/position-tr1um
```

各 `deploy -o` には新規または空のディレクトリを指定する。`core.sv` のトップは `bio_sampled`。`restart` をクロック立上りで取り込むと初期化し、その後は `sample_enable` が成立した立上りでのみ進む。入力は `sampled_gpio[31:0]`、出力は `pad_data[31:0]`、駆動許可は `pad_oe[31:0]`。仕様抽出・汎用RTL・ボードプロジェクトの生成はRust実行ファイルだけで行える。`--run-tools` を外すと、合成・配置配線を後から実行できるプロジェクトを生成する。

| 出力 | 確認するファイル | 検証の範囲 |
|---|---|---|
| 機能・半導体候補 | `position-spec/report.html`、`report.json`、`architecture.svg` | 機能セルと状態更新式、部分配置、条件付きの製品比較 |
| 汎用RTL | `position-rtl/core.sv`、`report.json` | 選択したサンプル契約とプログラム・RTLのハッシュ。出力だけでは帰納証明は未実施 |
| ULX3S 85K | `position-board/ulx3s-85/{top.sv,pins.lpf,route.json,top.bit}` | 2段入力同期、外部リセット、25 MHz基準、16,384クロックごとに1回の更新。配線・Fmaxはボード実装の結果 |
| TR-1um | `position-tr1um/position.structural.v`、`sampled_proof.json` | 専用のサンプル回路をマッピングし、リセットと任意の1ステップについて回路とマップ済みレジスタ・端子を比較 |

25 MHzと16,384はこのプロジェクトの設定値。機械語から原機の絶対周期を推定した値ではない。同期段の遅延、サンプル間に収まる短パルス、初期化前の端子変化、命令退役時刻、アナログ端子特性には別の検証を要する。起動時の暗黙待機、複数待機・複数読取り、未指定の使用GPIO、ボード発振器と異なる設定は診断を確認する。`timing-equivalent` と `cycle-equivalent` の要求が満たせない場合は `UNSUPPORTED` で終了する。

Yosysを使って、機械語から抽出した転送、機能グラフの再構成、実際の `deploy` 出力のレジスタ・端子を検査できる。Pythonはこの開発用検査で使用する。

```sh
python3 tests/spec/circuits/prove_architecture.py "$(command -v yosys)" build/position-spec \
  --functional --sample-rtl build/position-rtl/core.sv
```

ULX3Sのビット列生成にはYosys、nextpnr-ecp5とecppack、TR-1umのサンプル回路にはYosysと同梱のセル定義を使用する。この経路では、プロジェクトの周期に1周分の退役命令数が収まらない場合も診断する。Yosysは `BIO2RTL_PROOF_YOSYS` でも指定できる。評価用プログラム、予算、結果は [今回の評価](results.json) と [従来の総合試験](../acceptance-hc/README.md) を参照。

## 評価結果

実装例は同一の112バイトの位置計数BIOから生成した。[回路図](position/architecture.svg) · [選定レポート](position/report.html) · [機械可読レポート](position/report.json) · [汎用RTL](position/core.sv) · [ULX3Sレポート](position/ulx3s-85/route.json) · [TR-1um証明記録](position/sampled_proof.json)。この例のULX3S配置配線は25 MHz制約を満たし、報告Fmaxは214.04 MHzだった。TR-1umは280セル、1,004,823.90 µm²。Fmaxは入力イベントを受け取れる頻度とは異なる。この設定の観測間隔は16,384基準クロックである。

| 試験 | 固定12本 | 既存の予備3本 | 今回の未使用3本 |
|---|---:|---:|---:|
| 通常の部品選定、サンプル指定deploy | 12/12 | 3/3 | 3/3 |
| 独立仕様と公式BIOのデータ・出力許可が有限入力で一致 | 12/12 | 3/3 | 3/3 |
| 独立仕様と公開経路が出力した汎用RTLが有限入力で一致 | 12/12 | 3/3 | 3/3 |
| 機能グラフと公開RTLの初期化・帰納ステップ | 11/12 | 3/3 | 3/3 |
| ULX3Sビットストリーム、TR-1umマップ済み回路の証明 | 各11/12 | 各3/3 | 各3/3 |

固定12本と予備3本は各301サンプル。改修前もモデル出力を使った評価経路で同じ14本のビット列とTR-1um回路が得られていた。今回の変更で同じプロジェクトから正式なCLIで再現できるようになった。15本中14本では汎用RTLが従来のモデル出力とバイト単位で一致した。独立レーン制御の `lane_interlock` では選定用の補助条件にだけ使う4本の内部ワイヤが省かれた。この入力も出力許可と状態の帰納証明を通過した。時間等価の要求は今回も15本すべてで `UNSUPPORTED`。別途、位置計数の生成済みボードラッパーで、更新直前と直後のデータ・駆動許可を302回の更新にわたり検査した。

| 改善が見られた入力 | 今回取り出せた状態更新 | 内部状態の保持ビット数（前 → 後） | 新しい専用ICによる部分実装 |
|---|---|---:|---|
| batch_meter | 条件付き16ビット加算・保持 | 17 → 17 | 制御・公開を含む全体は未配置 |
| position | 正負の単位ステップと保持を含む12ビット双方向計数 | 13 → 13 | SN74HC193N ×3 |
| dose_remaining | ロード付き7ビット減算と保持 | 33 → 8 | SN74HC193N ×2 |
| pulse_peak | 8ビット計時と8ビット条件付き最大値保持 | 64 → 16 | 計時値から保持回路への接続を復元 |
| interval_alarm | 8ビット飽和計数、条件付き計数と保持 | 41 → 17 | 部品適合条件は個別レポート参照 |
| serializer | 16ビット並列ロード・左シフト | 17 → 17 | CD74HC194E ×4 |
| watchdog | 5ビットの条件付き計数 | 32 → 5 | 再起動条件と公開が残る |

表の名称は状態更新式に照合した機能回路の種類で、BIO全体の用途名は別項目。保持ビット数は入力履歴を含む内部状態の見積り。生成した全フリップフロップの個数やMCUのSRAM予約量とは別に扱う。新しい部分実装は、計数クロック・ロード制御・非同期クリア・カスケードの整定・サンプル出力公開の条件を別途満たす必要がある。12本では9パッケージ以下の全体構成は得られなかった。12本すべてでRP2040とRP2350Aの条件付き候補を得た。小規模MCUは個々のGPIO・実装資源を照合した結果を掲載している。[製品ごとの判定](results.json)

### 失敗箇所と証明範囲

従来の `functional::recognize` は、単一のセルの式や既に見つかった部分回路から照合を始めた。保持・増減・ロードが優先MUXの別々の葉になると、保持や論理式を見つけても計数器全体が残った。追加した照合では状態D入力から優先MUXをたどり、成立可能な条件、データ、前回値を束縛し、再構成した更新式の各保持ビットをBDDで照合する。ピーク保持のビット幅については、初期状態と全許容入力に対して先に証明した計時ワードの上限255を使って、保持ワードの上限255を証明した。[機能照合](../../src/spec/functional/actions.rs) · [値域の閉包](../../src/word_updates/gpio/functions.rs)

新規3本は仕様・アセンブリ・独立参照・入力列を改修前のコミット `dd44c23` で固定した。公式のリンク後検査で指摘は0件。各285サンプルでデータと駆動許可を比較し、3本ともULX3Sの25 MHz配置配線とTR-1umマッピング後の帰納証明を完了した。`credit` は6ビット、減算と定数45のリロードを認識し、HC193 ×2を部分候補とした。`queue_flags` は4ビットの状態を抽出した。`travel` は9ビットの状態と加減算を抽出した。後二者にはフラグバンクと双方向カウンタの上位機能名が付かなかった。`travel` の更新は独立した2個の1ビット要求を加減算する式で、優先MUXに符号別の葉がない。上位名の有無はRTLの動作検査から独立している。[独立仕様・参照計算](../../tests/spec/sample-route/reference.py) · [試験入力と機械語ハッシュ](../../tests/spec/sample-route/manifest.json) · [travelの再現入力](../../tests/spec/sample-route/listings/travel.dis)

3,940バイトの `mixer` では、サンプルRTLを生成し301点が一致した。今回の既定ULX3S経路はABC9変換中にWASMスタックを使い切り、ビット列は未生成。TR-1um生成は60秒、全体の帰納証明は150秒で打ち切った。従来の別経路では配置段階の見積りが11,495 COMB、79 FF、1.54 MHzで、要求25 MHzに届かず180秒で配線を打ち切った。これらは別々の実行結果である。[機械語](../../tests/spec/acceptance/listings/mixer.dis) · [従来の代替経路と再試験](../acceptance-hc/regression.json)

### 再試験

リポジトリ先頭で空の出力先を使う。以下の開発用試験はYosys、Icarus Verilog、ECP5ツールを使用する。未使用3本の再アセンブルと公式APB比較にはRISC-Vツール、参照コミットのbio-simと標準APBシミュレータが必要。`BIO_SIM` はそのチェックアウト、`BIO_APB_SIM` はビルドしたシミュレータのパスに設定する。

```sh
export BIO2RTL_PROOF_YOSYS="$(command -v yosys)"
cli=target/release/bio2rtl
python3 tests/spec/acceptance/build.py "$BIO_SIM" build/recheck/original-bio
python3 tests/spec/acceptance/observe.py build/recheck/original-bio "$BIO_APB_SIM"
python3 tests/spec/acceptance/observe.py build/recheck/original-bio "$BIO_APB_SIM" --reserve
python3 tests/spec/acceptance/sample_deploy.py "$cli" build/recheck/acceptance
python3 tests/spec/acceptance/board_samples.py position build/recheck/acceptance/position/portable build/recheck/board
python3 tests/spec/sample-route/evaluate.py "$BIO_SIM" "$BIO_APB_SIM" "$cli" build/recheck/new --targets
python3 tests/spec/sample-route/check_failures.py "$cli" "$BIO2RTL_PROOF_YOSYS" build/recheck/negative
python3 tests/spec/circuits/architectures.py "$cli" build/recheck/fixed --prove-with "$BIO2RTL_PROOF_YOSYS"
python3 tests/spec/circuits/partition.py "$BIO2RTL_PROOF_YOSYS" build/recheck/fixed/filter
cargo test --all-features --all-targets --locked
make release-regression
```

このページの測定は既定の組み合わせ回路の記録である。追加の `word_implementation = "shared"` によるmixerとフィルタの25 MHz配置配線結果、TR-1umセル数、分割証明は[演算器共有の評価](../word-scheduling/README.md)に掲載した。
