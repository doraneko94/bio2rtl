# bio2rtl

[English](README.md)

**Baochipで試作したBIOを、半導体の機能単位で再構成します。** bio2rtlはFPGAの論理素子やASICの標準セルを使います。bio2specは同じBIOの意味解析を使い、必要な機能回路、信号接続、専用ICとMCU内蔵回路への割り当てを示します。

## 同じ機械語から試す2つの移植デモ

以下のBashコマンドはbio2rtlのルートで実行します。各回に新しい出力先を使います。両デモとも編集可能なアセンブリから始めます。RV32I対応GNU binutils（`riscv64-linux-gnu-*`）、Python 3、Rust、Verilator、C++、Makeを用意します。FPGA・ASIC・証明にはSAT/ABC対応Yosys、nextpnr-ecp5、Project Trellis、openFPGALoader、Xschemを使用します。通常の`spec`は製品DBを内蔵しています。

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
export BIO2RTL="$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")"
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
git clone https://github.com/baochip/bio-sim.git build/practical-bio-sim
export BIO_SIM="$PWD/build/practical-bio-sim"
git -C "$BIO_SIM" checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C "$BIO_SIM" build
pipx install git+https://github.com/baochip/bio-loader.git@a827a3c944c44c1b507e4eab55c76fc67871a8ca
bio-loader --help
```

ASIC工程ではOpenSUSI-TR10付属のXschemとPDKを利用できます。通常のWSLではWSLgとXschemを準備し、下記のPDKを取得します。OpenSUSIでは`PDK_ROOT`を既存PDKへ向けます。 [Setup](docs/SETUP.md)

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

USBシリアルを所有するOSでbio-loaderを実行します。Windowsではコンソール手順で列挙したCOMポートを選び、WSLで新しく作った機械語のWindowsパスは`wslpath -w`で確認できます。通常のローダーは空きBIOコア1個とFIFO0を確保し、起動時には保存済みBIOを復元します。デモを切り替える際は信号ジャンパを外して新しい機械語・パッドを先に設定し、電源を切って配線を切り替えます。機械語、コンソール、配線がそろってからホストGPIOを初期化してください。 [Xous BIO loader](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs)

両デモともDabaoのBIO Quantumは50 kHz（周期20 µs）です。カウンタの各入力レベルは10 ms以上（500周期）、PDMのTICK半周期は公称500 µs（25周期）です。FPGAの入力取得周期はそれぞれ50 µs、20.48 µsで、専門ICは端子のエッジに応答します。3方式の比較対象は、同じ入力イベントを離して与えた後の整定出力です。[ローダーとシミュレータの検証](docs/practical/README.md#bio-loader-50-khz)

### Demo 1: Counter with capture register

#### Step 1. Write and simulate a BIO program

COUNT立下りで加算し、CAPTURE立上りで保存します。RESETはHighで両状態をクリアします。同時のCOUNT・CAPTUREでは加算後の値を保存します。 [BIO](examples/counter_capture_8bit/program.S)

```bash
NAME=counter_capture_8bit
D="examples/$NAME"
OUT="$PWD/build/walkthrough-$NAME"
mkdir -p "$OUT/assembly"
cp "$D/program.S" "$OUT/assembly/source.S"
${EDITOR:-vi} "$OUT/assembly/source.S"
python3 examples/assemble_bio.py "$OUT/assembly/source.S" "$BIO_SIM" "$OUT/assembly" | tee "$OUT/linked-check.json"
"$BIO2RTL" check "$OUT/assembly/program.dis" -c "$D/project.toml"
python3 examples/simulate_demo.py "$OUT/assembly/program.bin" "$D/sequence.csv" "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

GNU as/ldとbio-sim公式の回避・検査処理、objcopy/objdumpを使用します。`$OUT/assembly`にELF、機械語、逆アセンブルができます。公開ソースでは160バイト、リンク後エラッタ0件、整定後のDATA・OEが574点一致します。`$OUT/apb`にはAPB刺激と公式ログが残ります。

#### Step 2. Run the program on Dabao

PowerShellで下記のデモ専用手順に従い、元ファイルを退避して2ファイルを置換します。新しいXous作業コピーで`cargo xtask dabao dabao-console`を実行し、`target/riscv32imac-unknown-xous-elf/release/apps.uf2`をboot1の`BAOCHIP`へコピーして再起動します。以下の`PORT`はOSが列挙した実機ポート（Windows例 `COM7`）に合わせます。 [置換、書込み、復元コマンド](examples/counter_capture_8bit/dabao-console/README.md) · [ボード接続表](examples/counter_capture_8bit/README.md)

```bash
PORT=/dev/ttyACM0
bio-loader --port "$PORT" --code "$OUT/assembly/program.bin" --quantum 50KHz \
  --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11 --console
```

```text
test counter init
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test counter close
```

ジャンパはCOUNT 35→29、CAPTURE 2→31、RESET 27→32です。D0～D7の物理端子14、12、11、10、9、7、5、4から、それぞれ2.2 kΩと低電流LEDを経てGNDへつなぎます。LEDの期待値は順に`00、00、06、06、09、00`です。

#### Step 3. Migrate to an FPGA

ボードは従来のサンプル等価コアと25 MHz、1,250周期のラッパーを使用します。`$OUT/sample/core.sv`を確認します。

```bash
"$BIO2RTL" deploy "$OUT/assembly/program.dis" -c "$D/fpga/project.toml" -o "$OUT/sample"
```

```bash
mkdir -p "$OUT/fpga"
cp "$OUT/sample/core.sv" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' >synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json >route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
openFPGALoader -b ulx3s -m "$OUT/fpga/top.bit"
```

Dabao 33番をJ1-4（GND）へ接続し、COUNT/CAPTURE/RESETを順にJ1-6/8/7へ分岐します。LED0～7に保存値が出ます。両基板を独立給電し、Step 2の操作を繰り返します。`route.json`に資源数と配置後Fmaxが出ます。

#### Step 4. Migrate to dedicated commercial ICs

```bash
"$BIO2RTL" spec "$OUT/assembly/program.dis" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$OUT/wiring.md"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

`$OUT/spec/report.html`と`architecture.svg`で機能分解を確認します。配線照合の期待値は3パッケージです。DIPは3.3 Vで駆動し、各IC直近に100 nFを置きます。各ターゲットの出力と給電は分離し、GNDを共通化します。全ターゲットの給電後に入力を印加し、データ・桁上がりの整定後に観測します。 [全端子と購入型番](examples/counter_capture_8bit/wiring.md)

#### Step 5. Generate a dedicated ASIC schematic

FPGAラッパーとは別に時間等価版のASICを生成します。GPIO3の機能リセットと回路の起動リセットを区別します。スナップ周期は1,250です。

```bash
"$BIO2RTL" build "$OUT/assembly/program.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$OUT/assembly/program.dis" "$OUT/mapped" 1250 "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$OUT/assembly/program.dis" -c "$D/project.toml" --timing-evidence "$OUT/evidence" \
  --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

```bash
ls "$OUT/mapped/$NAME.structural.v" "$OUT/mapped/spice/${NAME}_core.spice"
python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(r["cells"], r["area_um2"], r["levels"])' "$OUT/timed/report.json"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/${NAME}_core.spice" "$OUT/mapped/xschem/${NAME}_core.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
```

セルを選んで下位回路を開けます。独立照合が確認するセル端子は1,901本です。時間等価コアの面積には入力同期・分周・初回制御・公開バンクを含みます。フルチップのパッド・物理PORは集計外です。 [セル数と証明](examples/counter_capture_8bit/asic/time-proof.json) · [下位回路図とシンボル](docs/practical/cells/)

### Demo 2: Serial-input pulse-density modulator

#### Step 1. Write and simulate a BIO program

8ビットをMSBから受信し、LATCHでLEVELを確定します。TICKごとに`誤差 + LEVEL`の下位8ビットと桁上がりを別々に保持します。Lowリセットは誤差と出力をクリアします。 [BIO](examples/serial_pdm_8bit/program.S)

```bash
NAME=serial_pdm_8bit
D="examples/$NAME"
OUT="$PWD/build/walkthrough-$NAME"
mkdir -p "$OUT/assembly"
cp "$D/program.S" "$OUT/assembly/source.S"
${EDITOR:-vi} "$OUT/assembly/source.S"
python3 examples/assemble_bio.py "$OUT/assembly/source.S" "$BIO_SIM" "$OUT/assembly" | tee "$OUT/linked-check.json"
"$BIO2RTL" check "$OUT/assembly/program.dis" -c "$D/project.toml"
python3 examples/simulate_demo.py "$OUT/assembly/program.bin" "$D/vectors.json" "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

GNU as/ldとbio-sim公式の回避・検査処理、objcopy/objdumpを使用します。`$OUT/assembly`にELF、機械語、逆アセンブルができます。公開ソースでは172バイト、リンク後エラッタ0件、整定後のDATA・OEが286点一致します。`$OUT/apb`にはAPB刺激と公式ログが残ります。

#### Step 2. Run the program on Dabao

PowerShellで下記のデモ専用手順に従い、元ファイルを退避して2ファイルを置換します。新しいXous作業コピーで`cargo xtask dabao dabao-console`を実行し、`target/riscv32imac-unknown-xous-elf/release/apps.uf2`をboot1の`BAOCHIP`へコピーして再起動します。以下の`PORT`はOSが列挙した実機ポート（Windows例 `COM7`）に合わせます。 [置換、書込み、復元コマンド](examples/serial_pdm_8bit/dabao-console/README.md) · [ボード接続表](examples/serial_pdm_8bit/README.md)

```bash
PORT=/dev/ttyACM0
bio-loader --port "$PORT" --code "$OUT/assembly/program.bin" --quantum 50KHz \
  --pads PB1,PB2,PB3,PB11,PB12,PC0 --console
```

```text
test serialpdm init
test serialpdm level 0
test serialpdm reset
test serialpdm start
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
test serialpdm stop
test serialpdm close
```

DabaoのジャンパはDATA 35→29、SHIFT_CLK 2→31、LATCH 34→32、RESET_n 5→27、TICK 4→26です。14番から2.2 kΩ、低電流LED、GNDの順につなぎます。受信・確定・リセット後にTICKを開始します。理論点灯率は順に0%、25%、50%、75%、99.61%、0%です。TICKは独立タスクで1 kHzを目標に動作し、実際の周期・明るさは実機で確認します。

#### Step 3. Migrate to an FPGA

25 MHz・Q=512の時間等価設定を使用します。マッピングでGPIO規則を生成し、公式CPU・周辺回路から証跡を生成します。合成前に`$OUT/timed/report.json`の証明水準を確認します。

```bash
"$BIO2RTL" build "$OUT/assembly/program.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$OUT/assembly/program.dis" "$OUT/mapped" 512 "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$OUT/assembly/program.dis" -c "$D/project.toml" --timing-evidence "$OUT/evidence" \
  --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

```bash
mkdir -p "$OUT/fpga"
cp "$OUT/timed/core.sv" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' >synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json >route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
openFPGALoader -b ulx3s -m "$OUT/fpga/top.bit"
```

Dabao 33番をJ1-4（GND）へ接続し、DATA/SHIFT/LATCH/RESET_n/TICKを順にJ1-6/8/7/10/9へ分岐します。LED0はHighで点灯します。両基板を独立給電し、Step 2の操作を繰り返します。`route.json`に資源数と配置後Fmaxが出ます。

#### Step 4. Migrate to dedicated commercial ICs

```bash
"$BIO2RTL" spec "$OUT/assembly/program.dis" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$OUT/wiring.md"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

`$OUT/spec/report.html`と`architecture.svg`で機能分解を確認します。配線照合の期待値は5パッケージです。DIPは3.3 Vで駆動し、各IC直近に100 nFを置きます。各ターゲットの出力と給電は分離し、GNDを共通化します。全ターゲットの給電後に入力を印加し、データ・桁上がりの整定後に観測します。 [全端子と購入型番](examples/serial_pdm_8bit/wiring.md)

#### Step 5. Generate a dedicated ASIC schematic

Step 3で同じ逆アセンブルから時間等価版のASICを生成しました。以下で構造Verilog、SPICE、Xschem回路図を確認します。

```bash
ls "$OUT/mapped/$NAME.structural.v" "$OUT/mapped/spice/${NAME}_core.spice"
python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(r["cells"], r["area_um2"], r["levels"])' "$OUT/timed/report.json"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/${NAME}_core.spice" "$OUT/mapped/xschem/${NAME}_core.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "${NAME}_core.sch")
```

セルを選んで下位回路を開けます。独立照合が確認するセル端子は1,961本です。時間等価コアの面積には入力同期・分周・初回制御・公開バンクを含みます。フルチップのパッド・物理PORは集計外です。 [セル数と証明](examples/serial_pdm_8bit/asic/time-proof.json) · [下位回路図とシンボル](docs/practical/cells/)

### 公開した2つの機械語での比較結果

| 項目 | Counter with capture | Serial-input PDM |
|---|---|---|
| BIO bytes / GPIO in→out | 160 / 3→8 | 172 / 5→1 |
| 購入済みDIP | 3 · SN74HC393N, SN74HC273N, SN74HC04N | 5 · TC74HC595AP(F), 2× CD74HC283E, SN74HC273N, TC74HC175AP(F) |
| ULX3S COMB / FF / BRAM / DSP | 61 / 44 / 0 / 0 | 56 / 51 / 0 / 0 |
| 配置後Fmax / 動作クロック | 216.92 / 25 MHz | 254.58 / 25 MHz |
| FPGAサンプル周期 | 50 µs | 20.48 µs |
| TR-1um セル / 面積 | 318 / 1,309,548.18 µm² | 333 / 1,318,280.88 µm² |
| Xschem | [318 cells](examples/counter_capture_8bit/asic/xschem/counter_capture_8bit_core.sch) | [333 cells](examples/serial_pdm_8bit/asic/xschem/serial_pdm_8bit_core.sch) |
| 論理・タイミング | 574 観測点, L1–L3 PASS | 65,536 TICK, L1–L3 PASS |
| Dabao / ULX3S / DIP | NOT_TESTED | NOT_TESTED |

両ASICの時間証明は所定の入力同期、スナップ、周期、標準分周器再起動を前提とし、L4はUNKNOWNです。通常のローダーのライブ入力は公式APBモデルで別途比較しました。実機のジッタ、取りこぼし、ブレッドボードの絶対タイミングは未測定です。 [Verification](docs/practical/verification.json) · [Bench tests](docs/practical/README.md)


3.3 Vの標準ロジックは74HCのDIPを優先します。同じ160バイトのBIOから選んだ3個のICの配線と、未知の12入力での選定・FPGA・ASICの試験結果を公開しています。[HC配線例](examples/counter_capture_8bit/README.md) · [独立総合試験](docs/acceptance-hc/README.md)

初期化後のサンプル単位で等価性を要求する場合は、同じ機械語とプロジェクトから汎用RTL、FPGAプロジェクト、TR-1um回路を生成できます。[コマンド・設定例・証明範囲](docs/sample-deployment/README.md)

12ビット増減計数、16ビット有効付き積算、並列ロード付き直列送信の3例で、入力条件を明示した74HC DIPの全体構成を生成します。[番号付き配線・選定レポート・端子からの検証](docs/control-mapping/README.md)

計数、独立シリアル保存、履歴判定では、発振・電源監視・位相生成を含めて9 IC以内の構成を選定できます。各入力の部品表、番号付き端子、GPIOが一致する観測条件を掲載しています。[自立動作回路と評価結果](docs/phase-source/evaluation.md)

入出力の時間等価を要求する場合は、公式RTLを使ってGPIO取得エッジ、分岐ごとの待機復帰期限、DATA・OEの公開を検証できます。[コマンド・評価結果・初期化条件](docs/io-timing/README.md)

## BIOの処理から市販ICを選ぶ

| 外部機能 | 機械語から認識する関係 | 結果 |
|---|---|---|
| 1ビットのパルス密度変調 | 加算の下位8ビットを帰還し、キャリーを別に保持 | [4 ICと機能図](docs/performance/reports/pulse_density_8bit/architecture.svg) |
| 8ビット飽和積算 | 比較・分岐と等価なキャリーがMUXを選択 | [5 ICと機能図](docs/performance/reports/saturating_integrator_8bit/architecture.svg) |
| 読出しと受信が独立したメールボックス | 受信・確定・送信中の3状態を2個のシフトレジスタICに配置 | [2 ICと機能図](docs/performance/reports/serial_mailbox_8bit/architecture.svg) |

`bio2rtl spec examples/performance/pulse_density_8bit/program.dis` で部品指定なしに再現できる。[デモのソース](examples/performance/)・[配線・操作・FPGA/ASIC評価](docs/performance/README.md)・[I²C再評価](docs/performance/i2c/README.md)・[12例の選定レポート](docs/performance/reports/)

### 等価性と実装方式の選択

`sample-equivalent` は取得済みの入力列に対する状態・公開値を比較する。`timing-equivalent` はプロジェクトの基準クロック、Quantum、起動手順に従い、入力取得とDATA/OE公開の時刻まで検査する。`cycle-equivalent` はサポートする回路の各クロックの契約を検査する。演算器共有は実装方式であり、`word_implementation = "shared"` を選ぶ場合も処理期限と公開条件を満たす必要がある。L4は電源投入・ロードを含む別の証明である。[設定・生成例](docs/io-timing/README.md)・[共有演算器と起動条件](docs/shared-timing/README.md)

## チップ選定のクイックスタート

```sh
git clone --single-branch --branch feat/bio2spec-resource-allocation https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
cargo build --release --locked --bin bio2rtl
target/release/bio2rtl spec tests/spec/parallel.dis
```

`build/spec/report.html` をブラウザで開きます。機械可読な選定結果は同じ場所の `report.json` です。自分のBIOを調べるときは `tests/spec/parallel.dis` をその逆アセンブルに置き換えます。出力先は `-o DIR` で変更できます。ビルドにはRustとホスト用リンカーを使います。完成した実行ファイルは部品データベースを内蔵し、Python、外部SDK、クロスコンパイラ、EDA環境のない端末でオフライン動作します。

先頭に機能回路図を表示します。回路の入力・出力、制御条件、初期値、更新前の値を使う箇所を下位の表で確認できます。単独の図は `architecture.svg` に保存されます。絶対クロックが不明な場合には、各周波数帯で処理可能な構成とタイマで厳密に設定できる条件を表示します。

![周期出力と独立カウンタ2個](docs/chip-selection/parallel/architecture.svg)

この例の周期生成器は1ビット、立下りカウンタ2個は各4ビットです。専用ICの一構成ではSN74LV393Aの独立した2回路で計数し、SN74LV273A 2個、SN74LVC1G74、LTC6900を合わせて5個のICを使用します。このサンプリング経路は3.3 Vのタイミング値を必要とするため、LV品を使います。可変PWMの例では4ビットの位相と動的設定値を比較します。パルス幅測定器のサンプリング周波数は3,906.25 sample/sです。[4例の入力・回路図・部品構成・MCU候補](docs/chip-selection/README.md)

初期化後の状態更新、起動時の端子動作、物理タイミングを個別に評価します。公式RTLとの既知の起動不一致は36入力中6件で、移植先の実機判定は **NOT_TESTED** です。CPUの処理能力は演算・データ転送・ポーリングからの概算です。詳細評価には `--emit-models` 等を利用できます。[実装と検証の範囲](docs/BIO2SPEC_SELECTION.md)

6ビットの最小値・最大値保持の例では、2個のレジスタがサンプルとロード信号を共有し、それぞれの比較結果で前回値を保持するか更新するかを決めます。詳細図では各ポートから元のワード回路までたどれます。別の例では、同じ論理信号を専用ANDゲートの端子とAVR内蔵LUTに割り当てています。[生成した図・レポート・証明範囲](docs/chip-selection/functional-mapping/README.md)

Baochipで試作したBIOを入力すると、保持ビット数、端子、イベント、演算量を専門IC・MCUの資源と比較できます。4分周器には、リセット後の位相を再現するSN74HC175単体の構成があります。I²C GPIOエキスパンダでは、ホストのアドレスやレジスタアクセスを変更できる場合にTCA9534とMCP23008を提示します。MCUについては、保持状態、同時に必要な一時値、実装別のRAM予約量、GPIO配置、処理時間の前提を確認できます。[選定例と再現手順](docs/semiconductor-selection/README.md)

## どのような出力が得られるか

例は、BIOのGPIO16を入力、GPIO18を出力とする4分周器です。3枚の図はいずれも、このプログラムを変換・評価した結果です。

### ASIC回路

標準セルの構造Verilog、SPICE、Xschem回路図、セル数が得られます。図は生成した回路図の一部で、リセット付きフリップフロップを示します。TR-1umのコアは **12セル、42,862.22 µm²**。リセット・I/Oの周辺回路を含めると16セル、51,526.06 µm²です。

![TR-1umのXschem回路図から取り出したリセット付きフリップフロップ](docs/figures/divider-tr1um.svg)

[12セルのコア回路図全体を見る](docs/figures/divider-tr1um-core.svg)

### FPGA回路

合成可能なSystemVerilog、基板用ラッパー、端子制約、書込み用ビットストリームが得られます。ULX3Sでは **3 LUT4・3 FF** を使用。図はリセット解除後の端子のRTLシミュレーションです。Dabaoを信号源としたULX3S実機でも、所有者が分周動作を確認しました。

![シミュレーションの4ミリ秒間のTICKとOUT。入力4周期で出力1周期](docs/figures/divider-rtl-trace.svg)

### チップの置換評価（開発中）

オフラインで読めるHTMLとJSONに、各条件の必要量・部品の能力・判定・出典が並びます。分周器に必要な信号は **2本**、ATtiny402のGPIOは **6本**。同じBIOプログラムでも、製品として **7本** を要求すると、この部品は不適合になります。

![ATtiny402のGPIO上限6本と、解析結果2本・製品要求7本の比較](docs/figures/divider-device-pins.svg)

FPGA使用資源と標準セル面積は、掲載した実装での値です。量産用チップの候補と性能モデルは冒頭の選定例から参照できます。[分周器の結果](docs/release-candidate/divider/report.json)・[I²Cエキスパンダの結果](docs/release-candidate/i2c/report.json)

## 用途に合わせてWSLを選ぶ

| 試す機能 | Windowsで使用する環境 |
|---|---|
| [**TR-1umでのASIC回路生成**](#demo-asic) | ISHI会のOpenSUSI-TR10用WSLには対応PDK、Xschemライブラリ、EDAツールが入っています。通常のWSLでのPDK設定は上のStep 5を参照してください。 |
| [**ULX3SでのFPGA実装**](#demo-fpga) | **一般的なUbuntu 24.04のWSL** にRust、Verilator、ECP5用ツールを入れれば実行できます。 |
| [**チップの置換評価**](#demo-bio2spec) | **一般的なUbuntuのWSL** にGit、Cリンカー、Rustがあれば実行できます。FPGAボードや合成ツールが手元になくても、ここから始められます。 |

TR-1um用には、ISHI会の配布ページで **Image for WSL version of OpenSUSI-TR10 (Tokai Rika)** を選び、使い続ける場所に展開します。取り出した `ext4.vhdx` のあるディレクトリでPowerShellを開き、初回だけ登録して起動します。登録済みなら既存の登録名とログインを使います。[ISHI会のイメージとログイン手順](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image)

```powershell
wsl --import-in-place bio2rtl-tr1um .\ext4.vhdx
wsl -d bio2rtl-tr1um
```

FPGAまたは置換評価には、普段のUbuntu WSLを開きます。これから導入する場合は管理者PowerShellで `wsl --install -d Ubuntu-24.04` を実行し、Ubuntuの初期設定を済ませます。[MicrosoftのWSL導入手順](https://learn.microsoft.com/en-us/windows/wsl/install)

選んだWSL内で、共通のRust CLIをビルドします。安定版Rustがなければrustupで導入します。記録したビルドはRust 1.100.1です。以下のデモはすべて**リポジトリ直下**から、新しい出力先を指定して実行してください。2例とも、実行可能なBIO機械語を含む `.dis` と設定を同梱しています。

```bash
sudo apt update
sudo apt install -y git curl build-essential
if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  . "$HOME/.cargo/env"
fi

git clone --single-branch --branch feat/bio2spec-resource-allocation https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
cargo build --release --locked --bin bio2rtl
```

<a id="demo-asic"></a>

## 関連例1　TR-1umのASIC回路を生成する

**ISHI会のWSLイメージ内**で、4分周器の命令表記と機械語が一致することを確認し、専用回路を生成します。

```bash
target/release/bio2rtl check examples/clock_divider_by4/clock_divider_by4.dis
target/release/bio2rtl build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/readme-asic
ls build/readme-asic/{clock_divider_by4.structural.v,spice/clock_divider_by4_core.spice,xschem/clock_divider_by4_fullchip.sch}
```

全体回路図を開くと、コア、電源投入時のリセット、出力ドライバを確認できます。以下の2つの条件付きリンクは、シンボルのディレクトリが旧名のIP62になっているイメージ用です。リンクは今回生成した回路図のディレクトリ内に作ります。

```bash
(
  cd build/readme-asic/xschem
  root="${PDK_ROOT:-$HOME/pdk}"
  if [ -d "$root/libs.tech/xschem" ]; then lib="$root/libs.tech/xschem"; else lib="$root/${PDK:-TR-1um}/libs.tech/xschem"; fi
  if [ -d "$lib/IP62_5_stdcell" ] && [ ! -e "$lib/TR-1um_5_stdcell" ] && [ ! -e TR-1um_5_stdcell ]; then ln -s "$lib/IP62_5_stdcell" TR-1um_5_stdcell; fi
  if [ -d "$lib/IP62LIB" ] && [ ! -e "$lib/TR-1umLIB" ] && [ ! -e TR-1umLIB ]; then ln -s "$lib/IP62LIB" TR-1umLIB; fi
  xschem --rcfile xschemrc.bio2rtl clock_divider_by4_fullchip.sch
)
```

得られるのは設計データです。ASICの製造と実測は未実施です。CソースからBIO機械語も作り直す場合は、TR-1um環境で公式bio-simを使う手順を参照してください。[Cツールチェーンの設定](docs/SETUP.md)・[回路図の構成](docs/XSCHEM_OUTPUTS.md)・[TR-1um PDK](https://github.com/OpenSUSI/TR-1um)

<a id="demo-fpga"></a>

## 関連例2　ULX3S用のビットストリームを生成する

**一般的なUbuntu WSL** にFPGA用ツールを追加します。再現に使用したのはVerilator 5.020と下記バージョンのYoWASPです。Python仮想環境は外部FPGAツールを動かすためのものです。このデモではRustコンパイラ内の論理データを使用し、TR-1um PDKのインストールは不要です。[Verilatorの導入・バージョン指定](https://verilator.org/guide/latest/install.html)・[YoWASPのECP5用ツール](https://pypi.org/project/yowasp-nextpnr-ecp5/)

```bash
sudo apt install -y verilator python3-venv
verilator --version
python3 -m venv build/fpga-tools
. build/fpga-tools/bin/activate
python -m pip install 'yowasp-yosys==0.71.0.0.post1285' 'yowasp-nextpnr-ecp5==0.11.1.0.post826' 'yowasp-runtime==1.96' 'wasmtime==47.0.1'
export YOSYS=yowasp-yosys NEXTPNR_ECP5=yowasp-nextpnr-ecp5 ECPPACK=yowasp-ecppack
export BIO2RTL_PROOF_YOSYS=yowasp-yosys VERILATOR=verilator

tools/reproduce_fpga.sh "$PWD/build/readme-fpga" ulx3s-85
python3 tests/deploy/verify_reproduction.py build/readme-fpga
```

このスクリプトは通常のCLIに分周器と2ビットI²C GPIOエキスパンダを入力します。両回路の端子シミュレーションと分周器のイベント等価性証明を行い、**LFE5U-85F-6BG381C** 向けに合成・配置配線して、両方のビットストリームを生成します。検査スクリプトはハッシュ、資源量、タイミング、証明範囲を保存済みの結果と照合します。

| `build/readme-fpga/` 内の成果物 | 4分周器 | I²C GPIOエキスパンダ |
|---|---|---|
| メーカー非依存の機能RTL | `divider/core.sv` | `i2c/core.sv` |
| 書込みファイル | `divider/ulx3s-85/top.bit` | `i2c/ulx3s-85/top.bit` |
| 論理合成の使用量 | 3 LUT4、3 FF、0 BRAM | 165 LUT4、49 FF、0 BRAM |
| レポートに収録した実機結果 | 所有者がDabaoを使い機能を確認。書き込んだハッシュと数値の実測は未報告。 | **NOT_TESTED** |
| オフラインレポート | `divider-report/report.html` | `i2c-report/report.html` |

ボード別のディレクトリにはラッパー `top.sv`、端子制約 `pins.lpf`、工程別の終了結果 `stages.tsv`、配置配線結果 `route.json` もあります。他のFPGAに移すときは、対象に合わせてラッパー、I/Oバッファ、端子、クロック、電気条件を設定して検証します。

<details>
<summary>DabaoとULX3Sを使って実機で試す</summary>

ULX3SはFTDI側のUSBを使用し、U1の85K刻印と基板版を確認します。以下の配線はv3.0.8とv3.1.8用です。J1は四角いランドが1番です。配線変更は電源を切って行い、各基板をそれぞれのUSBから給電します。GNDを共通にして、両側のI/Oが3.3 Vであることを確認し、電源端子同士はつなぎません。openFPGALoader 1.2.0はUSB機器にアクセスできる側で実行します。WSLからWindows版を呼ぶ場合は `wslpath -w` で書込みファイルのパスを変換します。[書込みツール](https://trabucayre.github.io/openFPGALoader/guide/install.html)・[ULX3S回路図](https://github.com/emard/ulx3s)・[Dabao端子表](https://baochip.github.io/dabao/pinout/)

| 信号 | Dabaoまたは測定器 | ULX3S |
|---|---|---|
| GND | 33番 | J1-4 |
| TICK / SCL | 分周器は34番（PB4）、I²Cマスターは27番（PB11） | J1-6（B11） |
| OUT / SDA | 分周器OUTは高インピーダンスのプローブへ、I²Cマスターは26番（PB12） | J1-8（A10） |
| RESET | 10 kΩでGNDへ。押した間だけULX3Sの3.3 Vにつなぐスイッチ | J1-7（A11）、Highでリセット |
| GPIO0 / GPIO1 | プローブ、または入力試験用の弱いプルアップ・プルダウン | J1-10（A9）/ J1-12（B9） |

信号ジャンパを開いた状態で基板を検出し、試験する回路のビットストリームをSRAMへ書き込みます。

```bash
openFPGALoader -b ulx3s --detect
openFPGALoader -b ulx3s -m build/readme-fpga/divider/ulx3s-85/top.bit
```

**分周器。** `test clock start`・`test clock stop` を備えたDabaoファームウェアを使います。`bio-loader --port PORT --console` で実際のrun-modeポートに接続し、クロックを停止します。PB4をTICKにつなぎ、RESETをかけて解除した後にクロックを開始します。出力4周期の間に入力16周期あることを確認します。入力実測が2 Hzなら期待値は出力0.5 Hz、定常デューティ50%です。停止中にOUTを保持すること、再開後に分周を続けることを確認し、最後に停止して再リセットします。分周器はTICK停止中でもリセットできます。[bio-loader](https://github.com/baochip/bio-loader)

元のBIOプログラムをDabao単体で試すには、電源を切ってFPGAを外し、PB4（34番）をPC0（14番）に接続し、出力プローブをPC2（11番）に移します。`PORT` を実際のシリアルポートに置き換え、次のコマンドで分周器をロードします。同じコンソールでクロックを生成し、入出力の周期数を比較できます。

```bash
bio-loader --port PORT --code build/readme-fpga/divider/program.bin --quantum 1MHz --pads PC0,PC2 --console
```

**エキスパンダ。** 電源を落として配線を変更し、マスターのSCL・SDAからDabao内のBIOスレーブを切り離します。SCL・SDAをそれぞれ3.3 Vにプルアップします（短い配線なら各4.7 kΩが出発点）。バスのジャンパを開いてSRAMに書き込み、バスを接続して、25 MHzのボードクロックが動作している状態でリセットします。

```bash
openFPGALoader -b ulx3s -m build/readme-fpga/i2c/ulx3s-85/top.bit
```

BaoProbeのエキスパンダ試験アプリで `id` の期待値は `0x20` です。`dir 0`、`out 2`、`out`、`in` の順に実行し、無負荷の出力では `0x02` の読戻しを期待します。`test` の出力順は0、1、2、3、0です。バスアナライザではアドレス `0x42`、repeated START、ACK、最後のNACKを確認します。マスターの設定は400 kHzです。2種類のDabao試験アプリは別途用意し、実機を測定したら、書込みファイルのハッシュと測定条件・値を記録します。[BaoProbe](https://github.com/J-IMPACT/baoprobe)・[実機記録形式とレポートへの反映](tests/deploy/hardware)

実機結果を後から追加するには、該当する記録ファイルをコピーして測定値を記入し、そのファイルと新しい出力先を指定して次のコマンドを実行します。回路の再生成は不要です。

```bash
target/release/bio2rtl report-hardware build/readme-fpga/divider \
  --record tests/deploy/hardware/divider.json -o build/readme-observed
```

</details>

<a id="demo-bio2spec"></a>

## 関連例3　bio2specで置換候補を調べる（開発中）

この開発ブランチでは、独立したカウンタ2個と周期出力1個を含む実行用BIOを使って試せます。プロジェクト設定も外部EDAツールも不要です。

```bash
target/release/bio2rtl spec tests/spec/parallel.dis -o build/spec-demo
```

`build/spec-demo/report.html` と同じディレクトリのJSONに、周期出力1本と独立した4ビットカウンタ2個の抽出結果が載ります。同じBIOから専用IC 5個の構成、RP2040またはRP2350AのPWM0AとPIO 3 SMによる構成、MCUと専用ICの混在構成を生成します。ホスト設定があれば実際のQuantum周期と照合し、機械語だけの場合は設定可能な整数分周値と周期の範囲を示します。生成PIOとPico SDKのコードを同じ場所に出力します。固定位相の波形は複数PWMスライスで同期起動できます。入出力方向が固定のサンプル回路ではCPU用コードも生成できますが、処理期限は未検証です。[Cプログラム・独立評価・実機試験手順](tests/spec/generality/README.md) 代替回路の実機動作は未検証です。[割り当ての手順](docs/BIO2SPEC_ALLOCATION.md)・[試験とタイミングの比較](docs/BIO2SPEC_RESULTS.md)

条件付き保持・シフト・タイマは、他の処理を残したまま部品に割り当てられます。レポートには、各部品の担当範囲とCPU・PIO間の転送量が出ます。シリアル受信例では転送をまとめると1更新48 Bから24 Bになり、全CPU版の転送は0 Bです。[型番・速度・独立評価・再現方法](docs/BIO2SPEC_COVER.md)

通常の選定と任意の詳細性能評価は、同じ物理資源とタイミングモデルを利用します。[選定モデル](docs/BIO2SPEC_SELECTION.md)・[開発用の性能評価手順](docs/BIO2SPEC_PRODUCTION.md)

次の `deploy` のデモでは、従来の製品要求との比較を試せます。

**一般的なUbuntu WSL** でRust CLIだけを実行します。生成された `build/readme-spec/report.html` をブラウザで開いてください。先頭の表は1行1型番です。見出しに必要値、各行にチップ側の値と判定（✓ 条件内、× 不足・不一致、? 未確認）が出ます。同じ比較内容をJSONの `candidates[].comparisons` からも読み出せます。

```bash
target/release/bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  -o build/readme-spec
printf '%s\n' '{"source":"Product connector","min_signal_pins":7}' > build/divider-7-pins.json
target/release/bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --requirements build/divider-7-pins.json -o build/readme-spec-7
target/release/bio2rtl deploy examples/i2c_gpio_2bit/i2c-gpio-hw.dis \
  --requirements technology/deployment/io-3v3-400khz.json -o build/readme-spec-i2c
```

同じコマンドで `--requirements` を省いても、同じ動作が抽出されます。このファイルは通信速度や端子の予備数など、製品側が決める条件にだけ使います。動作は機械語と端子設定から取得します。`function` や `properties` を指定したファイルはエラーになります。

| BIOから得た動作 | ICの仕様との比較 | 判定 |
|---|---|---|
| 分周器は立ち上がりごとに `1001` を繰り返し、4周期中2周期がHigh | SN74HC393の4分周出力は立ち下がりで更新し、リセット後は `0110` | 直接置換は不可。立ち下がり・同位相に変更したBIOでは、このICが論理上の候補になりました。 |
| シリアルパターンは `110` の後にHighを保持。別の3エッジ検出回路は `00` の後にHighを保持 | どちらもSN74HC393の繰り返し波形と異なる | 両方とも除外。ファイル名とプロジェクト名は判定に使いません。 |
| I²Cモデルに全128アドレスで読み書きを試すと、両方向で応答するのは `0x42` だけ | TCA9534とMCP23008が応答するのは `0x20–0x27` | 両方とも直接置換不可。レジスタの互換性と実端子のタイミングは未確認です。 |
| 分周器は信号2本、RP2350AはGPIO 30本 | 端子数は足りる。保存済みのdeployレポートには、このBIOをRP2350Aで実装した証跡がない | **Needs data（判定材料不足）**。必要端子数を7本にすると、GPIOが6本のATtiny402は除外されます。 |

1入力・常時駆動の1出力では、入力を保持すると状態が変わらず、エッジを繰り返すとイベントモデルの全状態が元に戻ることを確認します。リセット時の出力、出力が変わるエッジ、初期出力列と繰り返し列を記録します。データ線がオープンドレインの2線式インターフェースにはI²Cアドレス試験を適用できます。それ以外の独自動作は未判定になり得ます。独立したspecコマンドでは、回路マッピング工程で止まった4例からも0x20、0x21、0x41、0x43を抽出できました。セレクタ0〜3の初期値、書込みACK、repeated START読出し、外部入力の読戻しを試験し、レジスタの相違を表示します。通信全体の等価性は未証明です。論理的に一致した部品は調査候補です。`Qualified` は同じ設計・製品条件にひも付いた機能、端子タイミング、電気条件、実機の合格記録を要求します。[部品仕様と出典](technology/deployment/devices.json)・[選定コード](src/deploy/selection.rs)・[RP2350データシート](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf)

## 検証範囲と自作プログラムへの適用

分周器の機能RTLはイベント等価性証明に合格しています。保存されたBIO比較では、状態の一部を取り出した参照モデルを使い、初期化後、1 MHzのコア1基、GPIOの2段同期、その後のホスト操作なし、入力High・Low各128 µs以上を条件としています。状態の省略が公式RTL全体で妥当かについては一部未証明です。起動を含む比較はFAILです。I²CではACK、SDAの解放、バスタイミングを端子シミュレーションで検査しました。公式BIOとの任意長等価性とI²C実機試験は未確認です。FPGA配置配線後の形式等価性、端子の物理的な最高速度、ASICの実測タイミングも未確認です。広幅プログラムの起動込み証明（L4）は `UNKNOWN` で、一部のBIO命令は必要な証明が未完了です。[証明の範囲・ハッシュ](docs/release-candidate/qualification.json)・[検証ガイド](docs/VERIFICATION.md)

自分のBIOプログラムでは、実行可能な逆アセンブルと同じ場所にプロジェクトTOMLを置き、外部GPIOとイベント源または時間基準を宣言して、同じコマンドに入力します。ISHI会イメージでは `make release-regression` で同梱のイベント回路5例を確認できます。Rustの全テストは `cargo test --all-features --all-targets --locked` です。[プロジェクト設定](docs/TOML.md)・[CLI](docs/CLI.md)・[サンプル](examples)・[Apache-2.0ライセンス](LICENSE)

`bio2rtl spec 入力.dis --cpu-paths -o build/spec` は、生成した更新処理を対象CPU用にコンパイルし、命令経路の長さを出力します。公式シミュレータの起動ファイルを渡すと、複数BIOコアの入出力と共有資源も調べられます。12本の独立評価、部品候補、処理速度の検証範囲、再現手順を記録しています。[評価結果と再現手順](docs/BIO2SPEC_DECOMPOSITION.md)

大規模なサンプル回路では、設定した処理周期内で演算器を共有できる。3,940バイトのmixerはULX3Sで1,168 COMB、182 FFとなり、配置後推定83.73 MHzで25 MHz制約を満たした。[設定・再現手順と証明範囲](docs/word-scheduling/README.md)
