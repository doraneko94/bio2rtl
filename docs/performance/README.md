# 性能検証用BIOを動かす

同じ機械語から、外部端子の取得・公開時刻を検証したRTLと、低速の共通刺激で比較できる74HC回路を生成する。Dabao、ULX3S、ブレッドボードの今回の実機測定は **NOT_TESTED**。最初に電源、機能リセット、データ線、クロックの順で下表の配線を確認する。

| デモ・ソース | 何を観測するか | 標準ICの構成 | 結果 |
|---|---|---|---|
| [pulse_density_8bit](../../examples/performance/pulse_density_8bit/) | 誤差累積による1ビット変調。256 TICK中のHigh数が設定値に等しい | 283×2・273・175。下位8ビットと第9ビットを別々に保持 | [機能図](reports/pulse_density_8bit/architecture.svg)・[選定](reports/pulse_density_8bit/report.html)・[配線/BOM](hardware/pulse_density_8bit/wiring.md) |
| [saturating_integrator_8bit](../../examples/performance/saturating_integrator_8bit/) | センサ加算の上限を保持。250+50で255、次の加算でも255 | 283×2・157×2・273。キャリーを8ビットMUXの共通選択へ接続 | [機能図](reports/saturating_integrator_8bit/architecture.svg)・[選定](reports/saturating_integrator_8bit/report.html)・[配線](hardware/saturating_integrator_8bit/wiring.md)・[Dabao全8ビット配線](hardware/usb_integrator/wiring.md) |
| [serial_mailbox_8bit](../../examples/performance/serial_mailbox_8bit/) | A5を送信中に3Cを確定しても残りはA5。再ロード後は3C | 595と165。595内のシフト段・保存段と165内の送信段を個別に更新 | [機能図](reports/serial_mailbox_8bit/architecture.svg)・[選定](reports/serial_mailbox_8bit/report.html)・[配線/BOM](hardware/serial_mailbox_8bit/wiring.md) |

## 選定と代替部品

選定器には逆アセンブルだけを渡す。加算のオペランド、全結果ビットとキャリー、条件付き更新、出力の対応、または転送元の旧状態と各イベントを既存のBDDで照合する。期待する製品名、在庫、試験ベクトルは入力に含まれない。[改修前の6入力](baseline.json)・[端子モデルと負例](numbered-pin-tests.json)

| 対象 | 比較した代替案 | 採用判断 |
|---|---|---|
| PDM | 固定周期PWM、単位増加HC161、加算器+9ビット以上の保存 | PWMで同じ平均値を出しても各TICKのキャリー列は異なる。161は任意のLEVELを加算できない。8ビット用273に1 FFを追加するとリセットと同時保存が成立する。 |
| 飽和積算 | 外付け比較器、HC32によるOR、HC193 | unsigned 8+8の第9ビットが上限超過と同値。二つの4回路ORでも5 ICになり得る。購入済みの2個の157なら共通選択と固定Highで8出力を実現できる。HC193の増分は1に制限される。 |
| メールボックス | HC597、HC299 | HC597の入力ラッチとシフト段だけでは、独立クロックで変更する3個の8ビット状態を保持できない。HC299の共用シフト段も送信中の独立再受信を満たさない。595の格納クロックと165の並列ロードで独立性を維持する。 |

比較した固定機能品で、同じ系列・独立性を保つより少ない構成は確認できなかった。別のプログラマブルデバイスを選ぶ場合はMCU・FPGA欄を参照する。3デモ同時のブレッドボード実装は計11 IC。下表はパッケージ単位であり、各デモ単体は4・5・2 ICである。

| 実装部品 | 同時使用 / 購入数 | 置換 |
|---|---:|---|
| CD74HC283E | 4 / 4 | 選定型番 |
| SN74HC273N | 2 / 3 | 選定型番 |
| TC74HC175AP(F) | 1 / 3 | SN74HC175N相当 |
| TC74HC157AP(F) | 2 / 2 | SN74HC157N相当 |
| TC74HC595AP(F) | 1 / 2 | SN74HC595N相当 |
| TC74HC165AP(F) | 1 / 3 | SN74HC165N相当 |

買い置きの代替品はDIPの端子番号・論理極性・制御機能・電源範囲を照合した。各配線表に製品別データシートを添付した。[購入済み11型番と未使用のHC123・HC4060の端子モデル](../../examples/performance/bench-stock.json)も参照できる。外部TICK、RX_CLK、COMMIT、TX_CLKが機能入力となる。[Nexperia HC597](https://assets.nexperia.com/documents/data-sheet/74HC_HCT597.pdf)・[TI HC299](https://www.ti.com/product/CD74HC299)・[部品プロファイル](../../technology/deployment/devices.json)

## 共通治具

3.3 V動作。各系のGNDだけを共通化する。個別給電した基板の電源同士やDATA出力同士を接続しない。各入力用に10 kΩのプルダウン（RESET_n・LOAD_TX_nはプルアップ）を使用し、全ICに100 nFと近傍のGNDを用意する。LEDは各出力ごとに2.2 kΩを直列接続する。数値入力は8個のスイッチまたはジャンパで個別に3.3 V/GNDへ設定する。CLKがLowの状態で変更する。複数系へは同じ入力を分岐し、各出力は独立した測定チャネルで比較する。

| デモ | ホスト→Dabao BIOのジャンパ（物理端子） | 制御 |
|---|---|---|
| PDM | TICK 27→29、RESET_n 2→31 | ホストPB11・PC12、出力32。データ下位から14・12・11・10・9・7・5・4 |
| 積算器 | TICK 27→29、共通RESET_n押しボタン→31 | 全8出力を引き出すときは上表の専用ヘッダー版を3方式に使用。端子2はTOTAL5出力。RESET線は10 kΩでHigh、押すとGND。 |
| メールボックス | RX_DATA 35→29、RX_CLK 2→31、COMMIT 34→32、LOAD_TX_n 5→27、TX_CLK 4→26 | 順にPB5・PC12・PB4・PC10・PC11をホストが所有。TX_DATAは14。 |

普通の積算器のTOTAL4～7はDabaoヘッダーに出ていない。ヘッダー版はピンだけを再配置した別の機械語で、元の試験点を独立に再実行した。USBコンソールを使用し、PB13/14のUART2を無効にする。PC13はUSBスイッチ用に空ける。各デモともSD/QSPI1、SPI2、I²C0、PWMなどの競合する機能を使用しない。grant取得に失敗した状態では駆動を開始しない。Dabaoの33番、ULX3S J1-4を共通GNDとし、ULX3Sの機能入出力は個別の配線表に従う。FPGAの起動resetはJ1-7。外部クロックG2はボード上の25 MHzを使用する。[Dabaoピン図](https://baochip.github.io/dabao/pinout/)・[ULX3Sコネクタ回路図](https://github.com/emard/ulx3s/blob/master/gpio.sch)・[ULX3S端子制約](https://github.com/emard/ulx3s/blob/master/doc/constraints/ulx3s_v20.lpf)

### 書込みと実行

1. 既存Dabaoと同じloader・kernel・Xous設定および必要なアプリの復元用UF2を用意する。Windows PowerShellでリポジトリルートから次を実行する。スクリプトはXousの別コピーで既存の `test counter` と新しい `test perf` をビルドする。追加アプリが必要な場合は従来のxtaskアプリ一覧を用いる。
2. PROGを押しながらDabaoをUSBに接続し、BAOCHIPボリュームへ生成したapps.uf2をコピーする。書込み完了後にアンマウントしPROGで起動する。USBのdabao-consoleへ接続する。[既存コンソールの接続と復帰手順](../../examples/counter_capture_8bit/README.md)
3. ULX3SのFTDI側USBを接続してSRAMへ書き込む。同時試験では積算器だけ `usb_integrator` を選ぶ。J1-7をHighにしてからLowへ戻し、機能入力をアイドルにする。
4. 使用する治具を1台ごとに選ぶ。`init` がホストGPIOを確保し、`start` が確保したBIOコアのRAMへ命令をロードする。外部回路だけの試験では `init` を使用する。治具変更時は再起動する。

```powershell
.\examples\performance\console\build.ps1 -Xous C:\Rust\codes\xous-core -Output "$env:TEMP\apps.uf2"
```

```sh
openFPGALoader -b ulx3s --detect
openFPGALoader -b ulx3s -m docs/performance/hardware/pulse_density_8bit/compressed.bit
```

```text
test perf pdm init
test perf pdm start
test perf pdm reset
test perf pdm demo
```

LEVELを64、128、192に切り替え、各256 TICKでHighを64、128、192回確認する。TICK間でLEVELを変更しても出力は保持される。手動では `test perf pdm tick 8` で8回進められる。

```text
test perf integrator init
test perf integrator start
test perf integrator reset
test perf integrator demo
```

DELTAを50に設定する。`reset` が表示する案内に従い、共通ボタンでRESET_nを10 ms以上Lowにして解除した後、`demo` を実行する。観測順は0→50→100→150→200→250→255→255。任意のDELTAでも `tick` を使える。

```text
test perf mailbox init
test perf mailbox start
test perf mailbox reset
test perf mailbox receive a5
test perf mailbox commit
test perf mailbox load
test perf mailbox shift
test perf mailbox demo
```

`reset` は8回のゼロ受信、確定、ロードを行う。電源投入直後の保持バンクとTX出力は未定義。TX_DATAはTX立上りの直前に先頭ビットを読み、その後の立上りごとに次の値へ移る。`demo` はA5送信の途中で3Cを受信・確定してA5の残りを送信し、最後に3Cをロードする。8ビット送信後は0。STOREを受信エッジ・LOADのLow期間から離し、TX_CLKがLowの間にLOADを解除する。

ロジックアナライザの入力を3.3 V対応・高インピーダンスに設定し、同じTICKまたはTX_CLKと各系の出力に接続する。最初はホスト既定の10 ms保持で確認する。Dabaoでは `start` が返す実際のQuantum周波数を記録する（要求20 kHz）。コンソールでは例えば `test perf pdm dwell 5`、`dwell 2`、`dwell 1` と段階的に短縮し、各設定で同じdemoを繰り返す（他のデモでも同じサブコマンド）。1～100 msの範囲で、実際の立上り間隔は測定器で取得する。高速測定時には入力のHigh/Low幅、クロックとデータの距離、観測位置、測定器のサンプル周波数を記録する。コンソールのsleep時間に基づく値はクロック精度を持つ実測上限ではない。

## 比較結果

| 主実装 | FPGA COMB / FF | 配置後Fmax | TR-1umセル数 / 面積 µm² | 公式・RTL端子の有限比較 |
|---|---:|---:|---:|---:|
| PDM | 53 / 44 | 253.23 MHz | 279 / 1,109,046.64 | 125サンプル・65,056 ACLK |
| 飽和積算 | 106 / 74 | 146.39 MHz | 582 / 2,126,847.52 | 125サンプル・65,056 ACLK |
| メールボックス | 43 / 51 | 269.11 MHz | 280 / 1,183,859.90 | 186サンプル・96,288 ACLK |

全回路のBRAM・DSPは0。25 MHz・Q=512の時間等価構成はサンプル周期20.48 µs。取得対象の同期器入力から公開までは514 ACLK（20.56 µs）。外部非同期エッジからは取得位相に依存する。各レベルを512 ACLK保持した試験で入力エッジはすべて取得された。320 ACLKでは算術デモで32回中31回、192 ACLKでは16回だけ取得された。論理ICはサンプル間のエッジにも応答するので、この領域では3方式の共通動作条件を外れる。ロジックICの上限は3.3 Vでのカスケード伝搬、FFのsetup/hold、clear解除、負荷と配線を含め **UNKNOWN**。PDMはQ→2段加算→D、積算はさらに選択段を通る。メールボックスは各シフトの制約に加え、595の保存クロックから165のロード解除までにデータが整定する必要がある。

RP2040の既存120 MHzモデルによるCPU処理はPDM 860、積算1,031、メールボックス1,105クロック/サンプル。単純に割ると約140、116、109 kサンプル/秒。コード・SRAMアクセス・GPIOポーリングの仮定に依存し、実機割込みや配線遅延は未測定。各製品の適合条件は選定レポートのMCU表にある。[全実装の回路規模・生成時間・証明](performance.json)・[入力保持幅の掃引](speed-sweep.json)・[I²Cの再評価](i2c/README.md)

## 再現

参照仕様と刺激は7f25e4d、6本の初回評価と機械語は4c9763bで固定した。公式シミュレータ・エラッタ検査はbio-simの7e9c9615e1c900c7ddae1c4645a87078b217abc3を使用した。通常の選定はRustと内蔵カタログで動く。ディレクトリ内の `program.dis` と `alternative.dis` は独立参照・刺激を固定した後に作成した2実装である。機械語の再生成だけにRISC-V binutilsと公式エラッタツールを使う。EDA検証環境と公式バージョンは[起動検証の準備](../io-timing/startup/README.md)を参照する。

```sh
cargo build --locked --release --bin bio2rtl
export BIO2RTL="$PWD/target/release/bio2rtl"
n=pulse_density_8bit
"$BIO2RTL" spec "examples/performance/$n/program.dis" -o "build/performance/gallery/$n"
# 次は開発用。BIO_SIM、OBJ、BIO2RTL_PROOF_YOSYS、projection と observer を上記手順で準備
python3 examples/performance/assemble.py "$BIO_SIM" build/performance/images
for n in pulse_density_8bit saturating_integrator_8bit serial_mailbox_8bit; do
  for variant in program alternative; do
    run="build/performance/cert/$n/$variant"
    mkdir -p "$run"
    /usr/bin/time -f '%e %M' -o "$run/time.txt" bash examples/performance/build.sh "$n" "$variant" "$run" build/startup-qualification/projection build/startup-qualification/observer/observe
    bash examples/performance/board.sh "examples/performance/$n" "$run" "$variant"
    "$BIO2RTL" spec "examples/performance/$n/$variant.dis" -o "build/performance/spec/$n/$variant"
  done
done
python3 examples/performance/pins.py build/performance/spec build/performance/pins
python3 examples/performance/sweep.py build/performance/cert build/performance/speed build/startup-qualification/observer/observe
python3 examples/performance/reports.py build/performance/gallery
```

各ビルドは機械語から正式deployで生成したcore.svを使う。ボード用のピン割当てとラッパーを取得した後、時間等価のcore.svを同一バイト列のまま合成する。小規模デモでは組み合わせ演算の期限が足りるので演算器を時分割していない。サンプル単位、指定起動条件からの時間等価（L1～L3）、全電源状態を含むL4は別判定で、今回もL4はUNKNOWN。

全8出力のDabao版は `name=fixtures/usb_integrator`、`variant=program` で同じbuild.sh・board.shを使用する。配線表の再生成にはPython 3.11以降またはtomliを使用する。外観検査はNode 22以上とChromium系ブラウザで実行できる。

```sh
python3 examples/performance/publish.py build/performance/gallery build/performance/cert build/performance/cert/header/program build/performance/public
node examples/performance/check_views.mjs /path/to/chromium build/performance/gallery /path/to/baseline-mailbox-report build/performance/views
```

[回帰試験の機械可読結果](regression.json)・[旧画面](views/before-desktop.png)・[新画面](views/after-desktop.png)・[390 px幅](views/after-phone.png)・[A4印刷](views/after-print.pdf)・[残存する試験条件](../research-questions/performance/README.md)

旧Python版とのエクスポート成果物およびI²Cの4種のサイクルトレースは一致した。追加で中間RTLまでバイト比較すると、以前からあるRV32シフト量マスクの表記差が残る。回路面積10比較はすべて基準値と一致した。[中間RTL差の再現](../research-questions/performance/README.md)

### 固定評価を再実行する

```sh
cargo fmt --all -- --check
cargo clippy --all-features --all-targets --locked -- -D warnings
cargo test --all-features --all-targets --locked
make release-regression
cargo run --locked --example compare-mapped -- build/release_regression --executable-listings
make compare-python-outputs
python3 tests/spec/circuits/architectures.py "$BIO2RTL" build/recheck/fixed --prove-with "$BIO2RTL_PROOF_YOSYS"
python3 tests/spec/circuits/partition.py "$BIO2RTL_PROOF_YOSYS" build/recheck/fixed/filter
python3 tests/spec/selection/evaluate.py build/recheck/fixed build/recheck/score.json
bash tools/reproduce_fpga.sh build/recheck/boards
python3 tests/deploy/verify_reproduction.py build/recheck/boards
```

専門ICの既存18構成は[位相源の試験](../phase-source/evaluation.md)、定常動作のタイミングと起動は[時間契約](../io-timing/README.md)、[標準起動試験](../io-timing/startup/README.md)、複数入出力と負例は[複数GPIO試験](../io-timing/multiple-gpio/README.md)、大規模8入力は[共有演算器の証明](../shared-timing/README.md)に再生手順がある。今回追加した7機械語のリンク後エラッタ検査結果は各ソースのerrata.jsonで確認できる。
