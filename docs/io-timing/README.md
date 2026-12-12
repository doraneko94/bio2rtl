# BIOの入力取得とGPIO公開

`spec` は機械語だけで各周回の条件分岐、GPIO取得、レジスタ更新、DATA・OEへの書込みの順序を出力する。JSONの `functions.evidence.io_sequence.events` のPC、命令、分岐先をたどれる。退役命令数とクロック数の単位は別である。通常実行はオフラインで行える。

## 端子で成立する契約

コア0が1周につき1回、正規のx20書込みで待ち、1回GPIOを読む場合を対象とした。公式の登録済み命令RAM、両方向のGPIOスナップ、2段入力同期、位相の一致した同一基準クロック、整数Quantum、固定ホスト設定を使う。時刻Tをスナップの立上り、Qをその周期（ACLK数）とする。

| 基準エッジ | 外部観測とコアの動作 |
|---|---|
| T−2 | 外部入力を同期器の第1段で取得 |
| T−1 | その入力が第2段に到着 |
| T | 入力を凍結。同じエッジで前の周回のDATA・OEを公開 |
| T+1 | クロックゲートがコアを再開。命令のオペランド読取りは凍結済みの値を参照 |
| 周回中 | 分岐先ごとにGPR・GPIOのステージングバンクを更新して待機に復帰 |
| T+Q | その周回のDATA・OEを公開 |

各公開の間も端子の保持を観測対象に含む。基準エッジ間に収まるパルスは見落とし得る。任意の位相でレベルを検出するには、1周期と入力アパーチャ・クロック不確かさを合わせた時間より長い保持が必要になる。実装先のセットアップ、ホールド、Fmaxは未測定である。基準が25 MHz、Q=16,384の場合、取得周期は655.36 µs、取得から結果公開までは655.44 µs。Q=512ではそれぞれ20.48 µs、20.56 µsである。これらは試験プロジェクトのホスト設定である。

| 要求 | 今回の観測・前提 |
|---|---|
| サンプル等価 | 同一サンプル列での状態とDATA・OE |
| 時間等価 | 初期化済み境界から、同期器・スナップ・外部公開を全基準エッジで照合。次のスナップまでに命令処理が完了することも検査 |
| サイクル等価 | 従来の専用経路で個々の半クロックを検査。今回の生成器の保証は端子契約に対応する |
| 起動からの等価 | ロード、未起動コア、リセット、整列した境界への到達性が別途必要。今回の出力はL4 UNKNOWN |

内部の各レジスタ書込みについては、`report.json` の `register_write_strobes.edges` にPC、分岐先、書込み先、最小・最大ACLK数を保存する。原点は解放後のGPIO命令の証明境界である。異なる分岐の極値を合わせるため範囲が保守的になる場合がある。生成回路は外部公開まで保持できる内部演算を同じスナップで実行する。

## 再現

通常の選定は `bio2rtl spec tests/spec/sample-route/listings/travel.dis -o build/travel` で実行する。時間等価の開発用検証にはYosys、Verilator、C++コンパイラと固定版のbio-simを使用した。以下はリポジトリ直下で実行する。Yosysは実行可能な絶対パスを指定する。CPU射影は公式ソースのSHA-256を照合する。[検証した公式RTL](https://github.com/baochip/bio-sim/tree/7e9c9615e1c900c7ddae1c4645a87078b217abc3)

```bash
cargo build --locked --release --bin bio2rtl --example check-gpio-composition \
  --example check-retirement-control --example prove-counter-projection
CLI=$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")
YOSYS=$(realpath "$(command -v yosys)")
export BIO2RTL_PROOF_YOSYS="$YOSYS"
: "${BIO_SIM:?set BIO_SIM to the pinned upstream checkout}"
D=build/snapped-position
P=tests/spec/acceptance/listings/position.dis
python3 tests/spec/io-time/fixture.py "$P" "$D"
"$CLI" build "$P" -c "$D/project.toml" --build-dir "$D/mapped"
"$(dirname "$CLI")/examples/prove-counter-projection" "$BIO_SIM" "$D/projection" --yosys "$YOSYS"
bash tests/timing/prepare_snapped.sh "$P" "$D/mapped" 16384 "$BIO_SIM" "$D/projection" "$CLI" "$D/evidence"
"$CLI" deploy "$P" -c "$D/project.toml" --timing-evidence "$D/evidence" \
  --formal-yosys "$YOSYS" -o "$D/strict"
```

`core.sv` のトップは `sampled_loop`、ポートは `time_ref, reset, gpio_sample, data, oe`。リセット解除時の初期位相を合わせる。`timing-equivalent` に独立証跡を与えない場合や、周回・入力・クロックの契約を証明できない場合は成功しない。通常のサンプル生成は従来の `sample-equivalent` を明示する。[生成RTL](position/core.sv)・[プロジェクト設定](position/project.toml)・[証明結果](position/report.json)

新規4入力の再生は入力を `tests/spec/io-time/listings/*.dis` から選び、前記コマンドの周期を512に変更する。固定12入力は16,384。公式APB環境での有限比較は、公式の `make` でビルドした同じモデルのオブジェクトを使用する。以下の `OBJ` は `Vbio_bdma_wrapper.mk` のあるディレクトリである。

```bash
bash tests/spec/io-time/build_witness.sh "$BIO_SIM" "$OBJ" "$D/witness"
"$D/witness" "$D/evidence/cpu/imem.bin" "$D/strict/tr1um/sampled_proof.json" \
  "$D/vectors.json" "$D/finite.json" 17408
python3 tests/spec/io-time/selection.py "$CLI" build/offline-selection
python3 tests/spec/io-time/prove_requests.py build/offline-selection/travel/report.json "$YOSYS" build/travel-pins
python3 tests/spec/io-time/prove_serial.py build/offline-selection/serial_panel/report.json "$YOSYS" build/serial-pins
```

## 実測結果

| 指標 | 基準 0b588e4 | 改修後 |
|---|---:|---:|
| 既存12入力のサンプルRTL | 12/12 | 12/12、各RTLが基準版とバイト一致 |
| 同じ12入力の時間等価deploy | 0/12 | 11/12、初期化・位相整列を前提とする帰納証明 |
| 取得時刻・DATA/OE公開時刻まで公式モデルと結合した入力 | — | 既存11/12、新規4/4 |
| 少数ICで全体を構成できた既存12入力 | 3/12 | 3/12 |
| 前回の未使用4入力と追加1入力 | 0/5 | 2/5（inventory、serial_panel） |
| 既存12入力に対するMCU候補 | 12/12 | 12/12 |
| 今回事前固定した4入力 | — | サンプルRTL・時間等価RTL・公式有限比較4/4、全体IC構成0/4 |

既存12入力での待機復帰上限は59〜98 ACLK。入力ごとの時間とハッシュ、公式APB再生の失敗を含む記録を保存した。既存11入力は1024クロック準備後の最初の端子観測ですべて不一致。17,408クロック準備後は8入力で各1,048,576半クロック一致した。残りはinterval_alarm、watchdog、window_tripで、初期live wordの不一致を検出した。初期関係からの帰納と特定の起動手順でそこへ到達した実績は独立に集計する。[時間等価と有限比較](timing.json)・[選定・探索・通常CLIの測定](selection.json)

| 新規入力 | 外部から見た機能 | 復帰上限（ACLK） | 公式端子と独立参照 |
|---|---|---:|---|
| gray_delta | 現在値のGray変換と前回値のXOR | 48 | 268周期一致 |
| sticky_difference | 許可中の変化ビットを累積し、クリアを優先 | 68 | 268周期一致 |
| pair_balance | 独立した+1と−2の要求を5ビットで合成 | 56 | 268周期一致 |
| snapshot_sum | クリアまたは加算前の値を条件付きで保存 | 68 | 268周期一致 |

各入力274,432半クロックを比較した。4入力のソース、独立参照、刺激列、期待値・機械語のハッシュは機能改修前に固定した。[固定コミット](https://github.com/doraneko94/bio2rtl/tree/23ae11a1d7e40761e1f9a0c92345251df0c19aa8/tests/spec/io-time)

## 動的な出力許可の追加試験

以前の `sampled_bus` の説明をもとに、入力Lowで出力が解放される参照を試すと、194,596半クロック目で公式RTLと不一致になった。機械語は有効化の条件でx25により方向をクリアした直後にx24で同じビットをセットする。無効化の条件では対象ビットをクリアしない。いったん有効になったOE18・OE19が残るという参照は32周期で公式端子と一致した。既存機械語を保存し、アセンブリのコメントを訂正した。

入力で駆動・解放を反復する補足例 `direction` を別に作成した。32周期、1,048,576半クロックの公式端子比較が一致し、DATAと変動するOEの双方の公開について初期化後の帰納証明が通った。OEだけを1サンプル早く公開した負例を検出した。この補足例は事前固定4入力の分母から独立して評価した。[機械語と独立期待値の生成](../../tests/spec/io-time/direction)・[RTL](direction/core.sv)・[証明](direction/report.json)・[刺激と期待DATA・OE](direction/vectors.json)

## 外部位相信号を使用する専門IC構成

| BIO | パッケージ | 位相と状態更新 | 出力 |
|---|---|---|---|
| travel | HC193×3、HC273×2、HC139×1 | SAMPLEで増減要求を保持。両方Highで保持、片方だけなら1回計数 | [図](travel/architecture.svg)・[HTML](travel/report.html)・[番号付き端子](travel/report.json) |
| inventory | HC193×2、HC273×2、HC139×1 | ロードを優先して計数相を抑止。その他は相互排他の増減 | [図](inventory/architecture.svg)・[HTML](inventory/report.html)・[番号付き端子](inventory/report.json) |
| credit | HC193×2、HC273×2、HC139×1、HC688×1 | 旧計数値の非ゼロ判定を保持。ロード45を優先、ゼロで減算停止 | [図](credit/architecture.svg)・[HTML](credit/report.html)・[番号付き端子](credit/report.json) |
| serial_panel | HC595×1、HC273×2、HC139×1 | SAMPLEで要求とシリアル入力を保持。SAVEで旧6ビットを保存してからSHIFT | [図](serial_panel/architecture.svg)・[HTML](serial_panel/report.html)・[番号付き端子](serial_panel/report.json) |

SAMPLEで前周期の結果を出力用レジスタへ移す。HC193ではSTROBE_nをサンプル間で一度だけLowにし、選択した計数入力の立上りを1回作る。非選択側はHighを保つ。HC595ではSAVE_nとSHIFT_nを分離する。SAMPLEが取り込むレベルとBIOがT−2で取得したレベルの一致、初期化、各相の非重複と整定が必要である。外部からこれらの位相信号を供給できるシステムを想定した部品数である。自励動作には位相源を含めて再評価する。

端子チェックでは同時増減、桁上がり・借り、ロード優先、事前状態の保存、固定OEを調べる。実配線にはレジスタのCLK→Q、デコーダ遅延、計数器のカスケード、パルス幅とロード・クリア解除、次段のセットアップ・ホールドが加わる。例えばTIのHC139のG→Yは4.5 V・50 pFで最大44 ns、HC595のSRCLK/RCLKの最小High/Lowは4.5 Vで20 ns。これらの表に3.3 V直接指定の値がないため、ここでの3.3 V基板の最大周波数はUNKNOWN、実機はNOT_TESTEDとした。[HC193](https://www.ti.com/lit/ds/symlink/sn74hc193.pdf)・[HC139](https://www.ti.com/lit/ds/symlink/sn74hc139.pdf)・[HC595](https://www.ti.com/lit/ds/symlink/sn74hc595.pdf)・[HC273](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf)・[HC688](https://www.ti.com/lit/ds/symlink/cd74hc688.pdf)

回帰、端子配線の負例、実機の状態は[検証記録](verification.json)に、未解決の配置と起動の再現手順は[技術課題](../research-questions/io-timing/README.md)にまとめた。

起動時の公開バンクと初回スナップを検証する場合は、整数分周器の再始動に専用回路のリセットを合わせる方法を使用できる。公式APB手順、初期化前の端子、到達の前提、異なるホスト順序での反例と実行手順を別に記録した。[起動時の時間契約](startup/README.md)

[複数GPIOアクセスの時間等価展開、二時点比較、双方向OEの証明と再現手順](multiple-gpio/README.md)
