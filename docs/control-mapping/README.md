# BIOの更新条件から少数の74HC DIPへ接続する

12本の同一機械語を基準コミット `43b6822aaec6c8a1e7806cc1396d82688ad95c0d` と今回の通常CLIに入力した。3本で、初期化後の出力データと出力許可を再現する全体構成が新たに得られた。観測点はBIOのサンプル公開とICの整定をともに待った時点。入力周波数の上限、3.3 Vでの配線・負荷・スキュー、電源投入途中、実機での動作は未評価。

| 入力 | 番号付き配線を生成した部品 | 端子間の接続と成立条件 | 生成物 |
|---|---|---|---|
| position・12ビット位置計数 | SN74HC193N×3、SN74HC157N×1 | MUXでCOUNTをUPまたはDOWNへ渡し、他方をHighに保つ。前段のキャリー・ボローを次段へ接続。観測前にクリアし、方向変更はCOUNTが安定したHighの間に限る。実配線では切替時の偽クロックの有無とリップル整定を確認する。 | [図](position/architecture.svg)・[HTML](position/report.html)・[JSON](position/report.json) |
| batch_meter・16ビット有効付き積算 | SN74HC161N×4、SN74HC04N×1 | 共通の立上りクロックとENPを使い、RCOから次段ENTへ接続。反転したRESETで全段をクリア。許可をクロックの前後で保持し、次エッジまでに桁上がりを整定させる。 | [図](batch_meter/architecture.svg)・[HTML](batch_meter/report.html)・[JSON](batch_meter/report.json) |
| serializer・16ビット並列ロード付き直列送信 | SN74HC165N×2、SN74HC04N×1 | 下位段QHを上位段SERへ接続し、最終段QHを公開。ロード極性を反転。初回観測前にゼロを16回シフトする。並列データをロード解除まで保持し、シフトエッジを離す。 | [図](serializer/architecture.svg)・[HTML](serializer/report.html)・[JSON](serializer/report.json) |
| capture_register・別の複合IC試験 | SN74HC590AN×1 | GPIO0・1を独立した立上り計数・保存クロックへ、GPIO2をカウンタの負論理クリアへ接続。起動時に計数をクリアしてゼロを保存し、クロックを初期値へ戻す。動作中は計数・保存・クリアを分離。 | [図](capture_register/architecture.svg)・[HTML](capture_register/report.html)・[JSON](capture_register/report.json) |

各JSONの `allocation.configurations[].assignments[].pins` は電源、未使用入力、カスケード、出力を含む番号付きネットリストである。条件は同じ構成の `conditions`で確認できる。HC590Aには保存側クリアがない。保存値もゼロにする既存デモはHC393・HC273・HC04の3個を使用する。[デモの配線と574点の試験手順](../../examples/counter_capture_8bit/README.md)

## 12入力を同じ条件で比較した結果

| 指標 | 基準版 | 改修後 |
|---|---:|---:|
| 更新条件付きの状態セルの個数／それを含む入力数 | 8個／7入力 | 8個／7入力 |
| 製品のデータ経路へ部分照合できた入力（シフト履歴を含む） | 5/12 | 5/12 |
| そのうち更新条件付きセルと製品を対応付けた入力 | 3/12 | 3/12 |
| 全出力・OEを含む9個以下の条件付き全体構成 | 0/12 | 3/12 |
| 初期化・端子条件下で独立した製品モデルから全体案を検証した入力 | 0/12 | 3/12 |
| 条件付きでMCUを提示できた入力 | 12/12 | 12/12 |

更新条件付きセルは同じ `recovered_groups` で数え、別の認識方式による履歴・比較器などは `observed_groups` に掲載した。ビット幅は既存の7入力とも同じ。部分照合は状態セルの更新式の照合であり、未配線の信号を含む。端子単位の全体証明に合格した件数は別に集計した。MCUでは全12入力にRP2040とRP2350Aの条件付き案がある。各製品の資源・処理能力の前提はレポートのMCU欄で確認できる。

| 入力 | 認識した主な処理、幅 | 部分配置と残る条件 |
|---|---|---|
| position | 12ビット増減、同一クロック上の方向選択 | HC193×3の部分案から上表の4個の全体案へ |
| batch_meter | 16ビット増加、計数許可、優先クリア | 全体案は5個 |
| serializer | 16ビット左シフト、並列ロード優先 | HC194×4の部分案に加え、HC165を使う3個の全体案 |
| dose_remaining | 7ビットロードと飽和減算 | HC193×2。ロード値への加算、ゼロ時の抑止、固定上位出力が残る |
| pulse_peak | 8ビット計時、8ビット最大値保持 | 旧計数値の比較・保存とクリアを同一サンプルで接続する回路が残る |
| interval_alarm | 8ビット飽和計数、8ビット保持 | 境界で加算した値を保存してから計数をクリアする制御が残る |
| contacts | 履歴4ビットと現在の入力で5サンプルを判定 | HC194×1は履歴部分。判定結果の保持が残る |
| delimiter | 履歴6ビットと現在の入力でパターン判定 | HC194×2は履歴部分。7ビット比較とサンプルクロックが残る |
| watchdog | 5ビット計時、上限23、再始動 | 終端の比較結果を計数禁止と公開の両方へ接続する必要がある |
| window_trip | 比較・選択、1ビット保持 | 上下限の異なる比較条件をまとめた製品未選定 |
| lane_interlock | 条件、論理、2ビット状態 | 優先順位付き出力の製品配線未確定 |
| mixer | 3,940バイト、32ビット算術帰還 | 直接対応する専門IC未登録。サンプルRTLの有限比較は成立。ULX3S生成はWasmスタック枯渇、TR-1umと全体帰納証明は時間切れ |

## 開発に使用していないBIO

最初の4本の外部仕様、独立参照、336サンプルの入力と期待値、公式検査済み機械語は実装変更前に固定した。IC配線と旧来の部品単独判定の重複を訂正する前に、5本目と248サンプルも固定した。機械語のハッシュは再試験での同一性確認に使う。[初回の結果](first-pass.json)・[四つの機械語と参照](../../tests/spec/control-mapping/)・[追加の固定入力](../../tests/spec/control-mapping/audit-reserve/)

| 未使用BIO | 機械語 | 可変内部状態 | 改修後の照合・選定 |
|---|---:|---:|---|
| inventory | 96 B | 7ビット | 7ビット独立増減、同時相殺、37の優先ロード。HC193×2のデータ経路。レベル要求をサンプルごとのパルスに変換する回路が残る |
| expiry | 108 B | 5ビット | 5ビットの可変ロード・条件付き算術。消費量2と下限処理・空フラグを満たす専門IC配線は未確定 |
| serial_panel | 92 B | 12ビット | 6ビットシフト、シフト前の6ビットを別に保存。HC194×2のシフト段まで |
| window_sum | 104 B | 18ビット | 8ビット積算、2ビット計数、8ビット結果保持。4回目の加算・保存・再始動の配線が残る |
| arbiter_log（追加） | 108 B | 5ビット | エッジ条件、論理、イベントと状態更新を抽出。優先調停 を含む5ビット更新の専門IC全体案は未成立 |

最初の4本では更新条件付きセルが計1個から4個へ増えた。高機能ICの部分照合は1/4から2/4、全体案は0/4。追加の1本も全体案は0/1。5本とも通常CLIで条件付きMCUを提示した。各入力で同じ外部刺激に対する公式BIOとサンプルRTLが独立参照に一致し、初期化後の機能グラフの帰納証明が成立した。別の既存入力 `travel` では9ビット独立増減と同時保持を証明し、HC193×3の部分案が新たに得られた。

## 機械語と製品端子の照合

既存のワードDAGから一つの状態の算術部分を切り出し、対象状態に依存しない1ビットの要求を探す。独立増減の候補は、保持・増加・減少・同時成立の4通りを含む固定幅次状態をROBDDで比較する。既存の選択木が表すロード優先順位を外側に残す。GPIOの入力支持集合、前回入力の履歴、実際に駆動される全データビット、全32本のOEを照合してから製品の制御端子を束縛する。状態更新だけが一致する候補は部分実装に留める。

計数器は方向を持つ外部エッジまたはイネーブル付き外部エッジ、送信器は優先ロードとゼロ詰めシフト、複合ICは計数状態から別クロックの保存状態への接続を照合する。既存のパッケージ番号表、未使用回路処理、9個上限、製品比較を共有する。候補の制御GPIOと極性を有限個試す方式である。任意の残余制御を小規模ゲートへ合成する探索と、全製品にわたる最少個数の証明は実施していない。

番号付き端子の試験では製品データベースから独立してTIの端子番号から回路を再構成し、元のBIOから抽出したワード更新式とSATで比較した。初期化手順、観測可能な状態、許容入力での1ステップ、出力とOEを検査し、初期化・継続の前提それぞれに充足例があることも検査した。桁上がり断線・方向取り違え・誤ったロード制御・出力欠落・二重使用など、21の配線変異を構造検査またはSATで検出した。さらにシフト方向と保存時刻の2変異、独立増減の3変異を検出した。条件を満たした後の論理動作に対する証明で、基板の電気的検証は別途必要となる。[独立端子検査](../../tests/spec/control-mapping/prove_pins.py)・[更新式の変異試験](../../tests/spec/control-mapping/action_negatives.py)

製品のクロック有効エッジ、非同期ロード・クリア、シリーズ接続、保存回路の仕様はメーカーの資料に従う。[TI SN74HC193](https://www.ti.com/lit/ds/symlink/sn74hc193.pdf)・[TI SN74HC161](https://www.ti.com/lit/ds/symlink/sn74hc161.pdf)・[TI SN74HC165](https://www.ti.com/lit/ds/symlink/sn74hc165.pdf)・[TI SN74HC590A](https://www.ti.com/lit/ds/symlink/sn74hc590a.pdf)

## 再現コマンド

通常の選定はRust製CLIだけを使う。リポジトリ直下で実行する。

```sh
cargo build --release --locked
cli="$PWD/target/release/bio2rtl"
"$cli" spec tests/spec/acceptance/listings/position.dis -o build/position
"$cli" spec tests/spec/control-mapping/capture_register.dis -o build/capture-register
"$cli" spec tests/spec/sample-route/listings/travel.dis -o build/travel
```

開発用の検証では、Yosysの実行ファイルを `YOSYS` に、公式bio-simチェックアウトとそのAPBシミュレータを `BIO_SIM` と `BIO_APB_SIM` に設定する。サンプルRTLの試験にはIcarus Verilog、BIOの再アセンブルには既存のLLVMツールを使う。

```sh
git worktree add --detach build/control-base 43b6822aaec6c8a1e7806cc1396d82688ad95c0d
cargo build --release --locked --manifest-path build/control-base/Cargo.toml --target-dir build/base-target
python3 tests/spec/control-mapping/compare.py build/base-target/release/bio2rtl "$cli" build/control-comparison
for n in position batch_meter serializer capture_register; do
    python3 tests/spec/control-mapping/prove_pins.py "build/control-comparison/after/$n" "$YOSYS" "build/control-proofs/$n"
done
python3 tests/spec/control-mapping/action_negatives.py build/travel/report.json "$YOSYS" build/travel-negatives
python3 tests/spec/control-mapping/check_capture.py "$BIO_SIM" "$BIO_APB_SIM" "$cli" build/capture-reference
for suite in tests/spec/control-mapping tests/spec/control-mapping/audit-reserve; do
    BIO2RTL_PROOF_YOSYS="$YOSYS" python3 tests/spec/sample-route/evaluate.py "$BIO_SIM" "$BIO_APB_SIM" "$cli" "build/replay/$(basename "$suite")" --suite "$suite"
done
```

入力別の機械語ハッシュ、更新式、端子候補、探索量、時間・最大RSSは[旧版と新版の比較](comparison.json)、回帰と証明の範囲は[検証記録](verification.json)、未配置の各式と反例は[技術課題](../research-questions/functional-mapping/control-binding/README.md)に掲載した。FPGA・TR-1umを含む既存経路は[サンプルRTLの再現手順](../sample-deployment/README.md)を参照。
