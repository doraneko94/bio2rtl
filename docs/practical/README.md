# カウンタと直列PDMの検証記録

DabaoのBIO、ULX3S、市販ICの3通りで両デモを実行しました。BIOで動作を確かめた後はBIOを停止し、DabaoのメインCPUから試験信号を送りました。

| デモ | DabaoのBIO | ULX3S | 市販IC | 実機で確認した動作 |
|---|---|---|---|---|
| [8ビットカウンタの解説動画](https://www.youtube.com/watch?v=G8dgRv0rvxQ) | 確認済み | 確認済み | 3個で確認済み | COUNTで数え、CAPTUREで表示を更新し、RESETで消灯する |
| [直列入力型8ビットPDM](../../examples/serial_pdm_8bit/README.md) | 確認済み | 確認済み | 5個で確認済み | 設定値に応じてLEDの明るさが変わり、0で消灯する |

**デモを実行する方へ**　[日本語README](../../README_ja.md#environment) · [English README](../../README.md#environment) · [WindowsとWSLの環境構築](../SETUP.md)

[Xousのビルドと初回書き込み](../../README_ja.md#xous-build)では、同じビルドの `loader.uf2`、`xous.uf2`、`apps.uf2` を使います。[共通コンソールと容量確認](../../examples/dabao-console/README.md) · [3点のSHA-256](../../examples/dabao-console/SHA256SUMS.demo) · [統合前のハッシュ](preflight.md)。通常起動後に[修正版bio-loader](../../README_ja.md#bio-loader)でBIOを転送します。

機械語のSHA-256をもとにレポートを照合します。実機で確認したC版はカウンタ98 B、PDM 116 Bです。同梱のアセンブリ版（160 B・172 B）は同じ刺激列でのデジタル比較に対応します。

現行デモは、[配線と実行順](replacement-demo.md)と[検証結果](fpga-ports.json)を参照してください。どちらもCから生成した機械語を使い、FPGAは25 MHzを500分周します。汎用ツールの版は[両PRの固定SHA・疑似端末での転送試験](upstream-tools.md)に記録しています。

以下の表は開発時の試験記録です。[当時の版とハッシュ](verification.json)には、コンソール修正前のUF2と旧版のbio-loaderが含まれます。

## 修正と反例

| 検査対象 | 基準での結果 | 修正後の検査 |
|---|---|---|
| 確定レジスタをオペランドとする加算 | 通常CLIは2つの機械語のどちらからも全体転送を復元できず、部分候補を返した | 受信と確定の旧状態、確定値と加算の接続、剰余、桁上がりの保持をBDDで照合。2/2で5 IC |
| `selected_max` | 比較結果の反転を「0との等号」で表現したとき、左右ともゼロに確定する場合に有効な上界を取りこぼすことがあった | 等号の両側を調べ、ORの上界はどちらの選択枝も制約できる場合に採用。小幅の状態・入力を全列挙し、固定幅の桁あふれを含めて範囲に入ることを検査 |
| 番号付き配線の公開 | 配線資料とJSONを継続的に照合する試験がなかった | 対象6表すべてで、全DIPの電源・信号・未使用端子が一致。電気的な誤配線4件、公開表の改変3件を検出 |
| コア単体のXschem出力 | RCがコア単体の出力先になく、旧IP62のMOS・ラベル参照を解決できない条件があった | 同じRCを生成してPDKルートを正規化。WSLgで2図とも表示し、SPICE再出力のトップ端子順、全インスタンス、セル端子ごとのネット対応を検査 |
| ボード回帰の表示検査 | 白黒レポートへ変更後も旧アイコンを探していた | 新しい判定語と、従来の数値・ハッシュを照合 |
| 新規の公式シミュレータ観測器 | 長い試験では進捗とGPIOログを1ファイルに向けるとバッファの途中で混在した。Lowへの復帰を読み落とし、後続TICKを誤判定 | stdoutとstderrを分け、不完全な行をエラーにする。2つの機械語で全系列を再試験 |

最初の選定結果と2つの機械語は選定器の改修前に固定しました。正規化した旧状態を入力とするシフト・確定・算術を合成入力から抽出します。有限試験の刺激列と独立参照は検証にだけ使用します。[基準時の出力](../../examples/serial_pdm_8bit/before.json) · [値域解析](../../src/word_updates/interval.rs) · [機能照合](../../src/spec/connected.rs) · [端子配置](../../src/spec/connected_ports.rs)

## 旧構成で照合した範囲

| 対象 | カウンタ＋保持 | 直列入力PDM |
|---|---|---|
| 実行イメージ | 160 bytes | 本体・別実装とも172 bytes |
| 実行可能な公式APBと独立参照 | ライブGPIOで574点 | ライブGPIOで両実装各286点。全系列試験は各256設定×256 TICK、初期化と各半周期を含む137,984観測 |
| 専門IC | 3パッケージ、574点 | 5パッケージ、両実装65,536ビットと設定ごとのHigh数、設定変更・リセット・保持 |
| FPGA | 従来のサンプル等価コアを再生成、bit一致 | 同じ機械語を時間等価でdeploy、25 MHzで配置配線・bit生成 |
| 時間等価ASIC | Q=1,250、入力から公開まで1,252 ACLK | Q=512、入力から公開まで514 ACLK |
| 公式CPU・周辺回路との証明 | L1～L3 PASS、L4 UNKNOWN | 両実装でL1～L3 PASS、L4 UNKNOWN。標準起動の公式端子を各147,488 ACLKで比較 |

絶対タイミングの証明は同一基準クロック、同期付き入力、GPIOスナップ有効、指定のホスト設定・分周器再起動が前提です。通常のbio-loaderによるライブGPIOは別の有限試験で確認しました。DIPの物理動作ではクロック間の分離・入力の安定・整定が必要です。1サンプル中の同時イベントについては元のBIOと生成論理の順序を検査し、DIPの配線には非重複条件を付けています。

FPGAの再現に使ったツールはYosys 0.71（b4c586fd3、YoWASP）、nextpnr-ecp5 0.11.1、Project Trellis ecppack 1.4-82-g3afe7b5です。ボード・制約・seedを固定し、2つのビットストリームをバイト比較しました。GNU binutils 2.38でアセンブルし、Xschem 3.4.8RCでネットリストを再出力しました。

両コアのASICはパッド・物理PORを含まない構成です。同期、分周、初回スナップ、公開バンクの費用はセルのファンアウトを調べて、役割を共有するセルを一度だけ計上しました。Xschemの再出力SPICEには階層セルのトランジスタ接続も含まれます。配布ファイルではXschemが付けた絶対パスのコメントを相対化しました。[カウンタの内訳](../../examples/counter_capture_8bit/asic/area-breakdown.json) · [PDMの内訳](../../examples/serial_pdm_8bit/asic/area-breakdown.json) · [下位回路図・シンボル](cells/)

## 検証を再実行する

**WSLのBash（通常のUbuntuで可）**　[再生成ガイドの手順1](../REBUILD_ja.md#sim)で `BIO2RTL` と `BIO_SIM` を設定し、同じ端末でリポジトリ直下から実行します。[再アセンブルとシミュレーションに使うツール](../SETUP.md#tools)に加え、端子比較用のIcarus Verilog（Ubuntuでは `sudo apt install -y iverilog`）を用意します。出力先は新規のディレクトリを指定してください。

```bash
cargo fmt --all -- --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features --all-targets
python3 tests/practical/validate_wiring.py
mkdir -p build/bench-check
rustc --edition 2021 --test tests/practical/stimulus.rs -o build/bench-check/host
build/bench-check/host
D=examples/serial_pdm_8bit
for variant in program alternative; do
  dest="build/bench-check/$variant"
  python3 examples/assemble_bio.py "$D/$variant.S" "$BIO_SIM" "$dest/assembly"
  "$BIO2RTL" spec "$dest/assembly/program.dis" --emit-models -o "$dest/spec"
  python3 tests/practical/serial_pins.py "$dest/spec/report.json" "$dest/spec/sampled-circuits.sv" "$dest/dip"
  python3 tests/practical/serial_apb.py "$dest/assembly/program.bin" "$BIO_SIM/build/bio_sim" "$dest/apb" --jobs 4
done
```

公式APB全系列試験では1回8設定ずつ独立に起動し、4 MHz・Q=200、20 ksample/sを設定します。1入力レベルを800 ACLK保持します。設定変更時の連続性、RESETで確定済み設定が失われないこと、同時イベントで参照する旧値は別の固定286点、BDD照合、負例でも検査します。DIPではキャリー切断、595のビット交換、確定クロック誤配線、帰還クロック欠落、桁上がりの保持欠落を両実装で検出します。[本体の反例](../../examples/serial_pdm_8bit/program-pins.json) · [別実装の反例](../../examples/serial_pdm_8bit/alternative-pins.json)

固定29機能と44入力の検査、標準起動11入力、共有演算器8入力、複数GPIOの6入力と13負例、既存2ビットストリーム、TR-1umの5回路10比較を再実行しました。I²Cは両開始位相を含む40条件を再実行し、既存の応答結果と一致しました。従来の組み合わせmixerのTIMEOUTや任意起動のL4は未対応です。[固定評価手順](../performance/README.md) · [複数GPIO試験](../io-timing/multiple-gpio/README.md) · [I²Cの速度別記録](../performance/i2c/results.json)

## bio-loader 50 kHz

**実機ではWindowsのPowerShellで[修正版bio-loader](../../README_ja.md#bio-loader)を使います。** 以下は周波数指定の検証記録です。旧版には[対話時に応答の一部が表示されない問題](preflight.md)があります。

この試験に使用した公式bio-loader 0.1.0（`a827a3c9`）の指定範囲は25,000～700,000,000 Hzです。両デモの機械語とパッド指定でCLIを実行し、20 kHzでの終了コード2と、50 kHzでの `bio clk 50000` の送信を確認しました。50 kHzでは疑似端末でパッド設定、両機械語の転送内容、対話モードへの移行まで検査しました。[公式CLIの検査](https://github.com/baochip/bio-loader/blob/a827a3c944c44c1b507e4eab55c76fc67871a8ca/bio-loader/bio_loader.py#L617-L626)

**WSLのBash（通常のUbuntuで可）**　公式bio-sim（`7e9c9615`）のAPBモデルでライブGPIOを使用します。下記はリポジトリのルートで実行します。`BIO_SIM`はルートREADMEでビルドした公式シミュレータのディレクトリです。カウンタのCSVから最後のCAPTUREとRESETの間にある追加のCOUNTだけを除くと、コンソールの操作列をそのまま再生できます。

```bash
OUT=build/loader-50k
mkdir -p "$OUT"
sed -n '1,25p;28,29p' examples/counter_capture_8bit/sequence.csv > "$OUT/led.csv"
python3 examples/simulate_demo.py examples/counter_capture_8bit/program.bin "$OUT/led.csv" "$BIO_SIM/build/bio_sim" "$OUT/led" --divider 500 --quantum-hz 50000 --hold-quanta 500
python3 examples/simulate_demo.py examples/serial_pdm_8bit/program.bin examples/serial_pdm_8bit/vectors.json "$BIO_SIM/build/bio_sim" "$OUT/tick" --divider 500 --quantum-hz 50000 --hold-quanta 25
python3 tests/practical/serial_apb.py examples/serial_pdm_8bit/program.bin "$BIO_SIM/build/bio_sim" "$OUT/full" --loader-timing --jobs 4
```

| 試験 | 基準クロック・分周と公称入力間隔 | 確認する出力 |
|---|---|---|
| カウンタのLED操作列 | 25 MHz / 500、各入力レベル10 ms | 26点のDATA・OEが一致。RESET、6回計数、保存、3回計数、保存、RESETで `00 → 00 → 06 → 06 → 09 → 00` |
| PDMの設定切替・RESET | 25 MHz / 500、各入力レベル500 µs | 286点のDATA・OEが一致。直列受信中の旧設定の保持、LATCHでの切替、RESET後の設定保持を含む |
| PDMの全設定 | 10 MHz / 200、TICKのHigh・Low各500 µs | 0～255の各設定で256 TICK、計65,536ビットの出力系列が独立参照と一致。High回数も256設定すべてで設定値に一致 |

どちらの分周でもQuantum周期は20 µsです。TICKの公称1 kHzは刺激列のクロック数から算出しました。公式シミュレータは2,000サイクルごとにトラップをAPBで読み出すため、ログの経過時間には追加のクロックが含まれます。LEVEL=128で毎TICK反転するPDM出力は255回変化し、連続する254区間の平均は1.016 msでした。[公式APBシミュレータの実行ループ](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sim/sim_main.cpp#L340-L358)

既存のスナップ有効時の両証跡ではQuantum解除から次の待機まで最大116 ACLKです。上表はライブGPIOで実際に機械語を実行した有限試験です。FPGA・ASICの時間証明は各プロジェクトのクロック、分周、スナップ設定に適用されます。専門ICとの比較では入力イベントを離して整定後の出力を観測します。[カウンタの時間証跡](../../examples/counter_capture_8bit/asic/time-proof.json) · [PDMの時間証跡](../../examples/serial_pdm_8bit/asic/time-proof.json)

## 同じ手順で再現するときの記録項目

使用したBIO機械語、UF2、ビットストリームのハッシュを記録します。BIOでの確認後、PDMは `test serialpdm level 0` を送って1 TICK以上待ちます。両デモとも `test close` で `Released`、続いて `bio clear` で `CLEAR` を確認します。再起動後にBIOが停止していることを確認し、同じ外付けLEDをFPGA、専用ICの順に移して各段階の結果を記録します。

- **カウンタ**　各操作の後で表示が `00 → 00 → 06 → 06 → 09 → 00` と変わるかを記録します。
- **直列PDM**　設定値ごとの明るさを記録します。オシロスコープがある場合は共通GNDを基準にTICKとPDM_OUTを別チャネルで観測し、半周期、ジッタ、256 TICK中のHigh回数を測ります。
