# 専門ICのクロック・位相・起動

通常の `bio2rtl spec program.dis` で、機械語の状態更新とGPIO公開を照合する。配線が成立した場合、`semiconductor_selection.specialist_ics` に外部制御型、基準クロック1本の型、自立型が現れる。`configuration_index` から電源・未使用端子を含む全配線、受動部品、成立条件を取得できる。各回路で同じ入力サンプル列を比較する。BIOのQuantumとRCの自由発振を位相同期させる機能はない。

13入力の部品表、番号付き配線、生成したHTML・SVGは[入力別評価](evaluation.md)で参照できる。公式BIO、論理モデル、起動・物理タイミングの検証範囲は[回帰記録](regression.json)にまとめた。

## 端子から見た一周

下の Q は CD74HC4017E のデコード出力。基準クロックの立上りごとに一つ進み、Q9の次はQ0に戻る。出力を取り込むQ2と処理パルスの間には未使用スロットを置く。1スロットの実時間を T とすると入力受付周期は10Tになる。

|回路|Q2 立上り|処理|次回公開まで|
|---|---|---|---|
|増減・ロード・ゼロ停止|要求・非ゼロ判定を取得し前回値を公開|Q5の間だけデコーダを許可。ロード要求を優先。選択した計数クロックがQ6でHighに戻る。反対側はHighを維持|Q6から6T|
|独立シフト・保存|データ・要求を取得し前回の保存値を公開|保存要求はQ4～Q5、シフト要求はQ7～Q8。同時要求でも保存が先|Q8から4T|
|終端監視|再始動要求と前回の比較結果を取得|Q6でゼロロードを優先。端数を含む同期カウンタ全段の計数許可と、次回公開するフラグに同じ比較結果を使う|Q6から6T|
|連続一致判定|現在入力と過去履歴で決定、現在入力を保持し前回の決定を公開|Q6で取得済み入力を履歴に挿入|Q6から6T|

カウンタの直接比較、シフト語と旧値保存の比較、各出力の方向を既存のワード更新・BDDで検査する。追加した終端比較はゼロ初期状態から終端までの帰納的不変条件を用いる。連続一致判定は、次の履歴ビット、全一致・全不一致・混在時の保持、公開の各式を照合する。ビット幅、端子番号、入力の並びはBIOから抽出する。

## 基板の部品と接続

|部品|主要な物理接続|
|---|---|
|MCP100T-300I/TT|2＝3.3 V、3＝GND、1＝POWER_OK。低電圧・起動期間はLow。HC273の非同期クリアへ直結|
|SN74HC132N|14＝3.3 V、7＝GND。1＝POWER_OK、2＝RC_SENSEまたは外部REF_CLK、3＝PHASE_CLK。4・5＝POWER_OK、6＝正論理クリア。9・10→8、必要時12・13→11でデコード出力を反転。未使用入力はGND、未使用出力は開放|
|CD74HC4017E|16＝3.3 V、8・13＝GND、14＝PHASE_CLK、15＝正論理クリア。4番がQ2、1番がQ5。保存・シフト用では10番がQ4、6番がQ7。未使用出力は開放|
|SN74HC08N（独立保存付きHC595の場合）|1＝デコーダの保存クロック、2＝POWER_OK、3→HC595の12番。起動中は保存クロックをLowに固定。クリア済みシフト段のゼロを電源監視解除時に保存する。HC595の10番はPOWER_OK、13番はGND|
|自立型の受動部品|20 kΩをHC132の3～2番間、100 nFを2番～GND間。さらにすべてのICの電源近傍に100 nFを1個ずつ置く|

基準クロック型では外部REF_CLKを監視解除時にLowに保ち、最初の下降までにリセット回復時間を確保する。自立型は電源投入のみ。電圧降下後の再始動には監視ICが仕様どおりリセットを再発行する波形を要する。初回取得はQ2。端子比較の開始境界は安定電源下の初期化完了であり、電源ランプ中のGPIOは未評価。[HC4017](https://www.ti.com/lit/ds/symlink/cd74hc4017.pdf)・[HC132](https://www.ti.com/lit/ds/symlink/sn74hc132.pdf)・[電源監視](https://ww1.microchip.com/downloads/en/devicedoc/11187f.pdf)・[HC595](https://www.ti.com/lit/ds/symlink/sn74hc595.pdf)

## 3.3 Vでの成立条件

RCが出力から充放電され、漏れを含む最終電圧が両方のシュミットしきい値を越えることが必要。出力High時の充電時間は近似的に `RC ln((VOH−VT−)/(VOH−VT+))`、Low時の放電時間は `RC ln((VT+−VOL)/(VT−−VOL))`。監視期間中にコンデンサを上側しきい値より高く充電する。監視解除で最初にクロックが下がる。最初の放電・再上昇までにHC4017のMR回復条件を満たすこと。R・実効Cの公差、温度・直流バイアス、漏れ、出力抵抗、しきい値、負荷で周期が変わる。20 kΩ×100 nF＝2 msは時定数である。

基板表のRC0603FR-0720KLは20 kΩ ±1%、885012206046は測定条件25 °Cで100 nF ±10%。この二つの初期公差だけを掛け合わせると時定数は1.782～2.222 ms、同じしきい値・出力振幅に固定した場合の周波数倍率は公称の0.900～1.122倍となる。実効容量の温度・バイアス依存、しきい値、遅延はこの範囲に含まない。これを周波数精度の保証値として用いることはできない。[Yageoの抵抗仕様](https://yageogroup.com/component-documentation/download/specsheet/RC0603FR-0720KL)・[Würthのコンデンサ仕様](https://www.we-online.com/components/products/datasheet/885012206046.pdf)

1スロットから配線スキューと素子の最大遅延を差し引いた時間が実端子の最小パルス幅を上回る必要がある。カウンタ型はQ2→Q5の3Tを要求・非ゼロ判定・HC139の安定に、Q6→次Q2の6Tを桁上がり・比較・セットアップに使う。独立保存型では保存完了から次のシフト開始まで2T。連続一致判定では外部入力から比較器・NANDを経由する最悪遅延分だけ、Q2より前に入力を安定させる。共有クロックの最小CLK→Q遅延とスキューによるホールド、クリア／ロード解除、同期カウンタのENP・ENT帰還も個別に確認する。公差の最も速い側でこれらを満たす必要がある。

通常運転のJohnson符号は周回を含め隣接状態間で1ビットだけ変化する。単一のデコード出力を使い、要求アドレスの切替中はHC139を無効にする。離散論理の無余分エッジ検査は通過。監視解除近傍、電源・配線ノイズ、端子でのダブルクロックや十分なパルス幅について実測値はない。3.3 Vで全経路を閉じる保証値が揃わず、最大周波数は **UNKNOWN**、基板は **NOT_TESTED**。[HC139](https://www.ti.com/lit/ds/symlink/sn74hc139.pdf)・[HC193](https://www.ti.com/lit/ds/symlink/sn74hc193.pdf)・[HC161](https://www.ti.com/lit/ds/symlink/sn74hc161.pdf)・[HC194](https://www.ti.com/lit/ds/symlink/cd74hc194.pdf)

## 時間源の選定範囲

自立型はHC132の1ゲートをシュミットRC発振に、同じパッケージの残りを極性変換に使う。基準クロック型では同じ端子配線のRC部分を置換する。LTC6900をこの構成に追加すると1 IC増え、travel・creditは10個になる。自由発振クロックに対する監視解除の位相も別途閉じる必要がある。HC74は2回路入りで、単体では10スロットの直接デコードを提供しない。HC161/163＋HC139の組み合わせは複数ビットが同時に切り替わる境界でデコーダのハザード対策を要する。HC4060は発振・分周を兼用できるが、離れた処理窓とその順序を作る追加回路が要る。今回はモデルと番号付き端子の証跡が成立した構成を掲載した。[LTC6900](https://www.analog.com/media/en/technical-documentation/data-sheets/6900fa.pdf)・[HC4060](https://www.ti.com/lit/ds/symlink/cd74hc4060.pdf)

## 再現

```sh
cargo build --offline --locked --release
target/release/bio2rtl spec tests/spec/sample-route/listings/travel.dis -o build/phase-travel
python3 tests/spec/phase-source/prove.py build/phase-travel/report.json yosys build/phase-travel/proof
```

通常CLIに必要な部品モデルはバイナリに同梱される。開発検証にはPython 3、Yosys、Icarus Verilog、GNU timeを使う。基準コミットのCLIを別ディレクトリにビルドし、次を実行する。

```sh
python3 tests/spec/phase-source/evaluate.py target/release/bio2rtl ../base/target/release/bio2rtl yosys build/phase-evaluation
for n in pulse_peak interval_alarm dose_remaining; do
  target/release/bio2rtl spec tests/spec/acceptance/listings/$n.dis --emit-models -o build/order/$n
done
python3 tests/spec/phase-source/order_witness.py build/order
```

実装前に固定した4入力を再ビルドして公式シミュレータと比較する場合は、公式bio-simのコミット `7e9c9615e1c900c7ddae1c4645a87078b217abc3`、GNU RISC-V binutils（riscv64-linux-gnu-）とリンク後検査器を使う。次の二つの変数に公式ソースのチェックアウト先とビルド済みシミュレータのパスを設定する。生成した4本の機械語・検査結果と168サンプルずつの期待値は[固定コーパス](../../tests/spec/phase-source)と比較できる。

```sh
python3 tests/spec/phase-source/freeze.py "$BIO_SIM_SOURCE" build/phase-frozen
python3 tests/spec/phase-source/stock.py build/phase-frozen "$BIO_SIM_BINARY"
git diff --exit-code -- tests/spec/phase-source/listings tests/spec/phase-source/manifest.json tests/spec/phase-source/vectors.json
```
