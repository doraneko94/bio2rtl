# BIOの機械語からレポートと回路を作り直す

[実機デモに戻る](../README_ja.md) · [English](REBUILD.md) · [ファイル一覧](#files) · [汎用RTL](#portable-rtl) · [時間設定](#project-settings) · [再現試験](#rebuild)

このページでは同梱のアセンブリ版を使って検証結果を再現します。READMEで `main.c` から生成した機械語とはバイト列が異なります。両者の入力、検証用データ、出力先は分けてください。

<a id="files"></a>

## どのファイルを使うか

コマンドの実行場所はWSLの `bio2rtl` リポジトリ直下です。`examples/` は提出版に含まれるファイル、`build/` は実行後に作られるファイルです。下表は `-o` を指定しなかった場合の出力先です。

| 用途 | カウンタ | 直列PDM |
|---|---|---|
| `spec` と `deploy` の入力 | [examples/counter_capture_8bit/counter.dis](../examples/counter_capture_8bit/counter.dis) | [examples/serial_pdm_8bit/serial_pdm.dis](../examples/serial_pdm_8bit/serial_pdm.dis) |
| `spec` の解析レポート | `build/counter/spec/report.html` | `build/serial_pdm/spec/report.html` |
| `deploy` の回路記述 | `build/counter/deploy/core.sv` | `build/serial_pdm/deploy/core.sv` |
| `deploy` が入力から取り出したBIO機械語 | `build/counter/deploy/program.bin` | `build/serial_pdm/deploy/program.bin` |
| `deploy` のGPIO割り当て・設定の出所・検証結果 | `build/counter/deploy/report.json` | `build/serial_pdm/deploy/report.json` |
| Dabaoに転送する同梱版 | `examples/counter_capture_8bit/program.bin`（160バイト） | `examples/serial_pdm_8bit/program.bin`（172バイト） |
| アセンブリ版のULX3S用ビットストリーム | `examples/counter_capture_8bit/fpga/top.bit` | `examples/serial_pdm_8bit/fpga/top.bit` |

`counter.dis` と `serial_pdm.dis` は、各デモの `program.dis` とバイト単位で一致します。入力名で出力先が決まるため、デモごとに名前を分けています。アセンブリを変更した場合は、[再アセンブル](#sim)した直後の `program.dis` と `program.bin` を使います。

> **再実行するとき**　`spec` と `deploy` は既存のファイルを上書きしません。出力先にファイルがある場合は、コマンドの末尾に `-o build/counter/spec-2` などを付け、新規または空のフォルダを指定します。

`main.c` から始める場合は、bio-simでビルドし、生成した `.dis` を `bio2rtl spec` に渡します。カウンタは3 IC、直列PDMは5 ICとなり、端子番号ごとの配線まで公開済みの構成と一致します。以下の再現試験には、公開したアセンブリ版の機械語を使います。[Cソース一覧と実行コマンド](../examples/BIO_SIM_SOURCES.md)

<a id="build-cli"></a>

## WSLでbio2rtlをビルドする

WSLのBashで `cd ~` を実行し、[提出版を取得](../README_ja.md#get-files)します。取得済みならリポジトリ直下に移動します。[Rust、Cargo、Cリンカ](SETUP.md#rust)を用意し、以下を実行します。解析と汎用RTLの生成には通常のUbuntu WSL、TR-1umの回路生成まで行う場合はISHI会のWSLを推奨します。

```bash
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
```

以下のコマンドはこのBashで実行します。`spec` と `deploy` は独立しています。必要なコマンドのうち、対象のデモの行を実行してください。

<a id="report"></a>

## 部品選定レポートを生成して読む

```bash
"$BIO2RTL" spec examples/counter_capture_8bit/counter.dis
"$BIO2RTL" spec examples/serial_pdm_8bit/serial_pdm.dis
```

WSLのBashで `(cd build && explorer.exe .)` を実行し、カウンタなら `counter/spec/report.html`、PDMなら `serial_pdm/spec/report.html` を開きます。各デモの `spec/` には、機能図 `architecture.svg` と解析データ `report.json` も出力されます。

まず **Summary** で機能とGPIOの入出力数を確認します。カウンタは入力3本・出力8本、PDMは入力5本・出力1本です。ICやマイコンの候補には動作条件があるため、次の順に確認します。

1. **Functional architecture** でF1などの機能番号を選び、表と図を照らし合わせます。カウンタではF1からF2へ値を渡す経路、PDMでは加算結果が次の加算に戻る経路を追います。
2. **Discrete IC solutions** の先頭にある全体構成を確認します。カウンタは3個、PDMは5個です。**Physical wiring diagram** を開くと端子番号を確認できます。部分構成は別の一覧にあります。
3. **Microcontroller solutions** の **Required sampling rate** は、両デモとも初期状態では空欄です。例としてPDMで `50` を入力し、単位に `kHz` を選ぶと、処理速度の推定上限を満たす候補はRP2040とRP2350Aです。型番を開き、**GPIO assignment** で入出力の割り当てを確認します。PicoのGP番号とICの物理端子番号は別の列です。
4. **Verification and limitations → Unresolved behavior** で、解析できなかった処理を確認します。未解析項目がなくても、実機での動作や電気的な条件は個別に検証する必要があります。

ブラウザでの表示例は、[PDMの機能と入出力](report-design/corrections/after/pdm-1366-functions.webp)、[MCUの比較](report-design/corrections/after/pdm-1280-mcu.webp)、[カウンタのGPIO割り当て](report-design/corrections/after/counter-1366-pins.webp)で確認できます。

<a id="portable-rtl"></a>

## 汎用RTLを生成する

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/counter.dis
"$BIO2RTL" deploy examples/serial_pdm_8bit/serial_pdm.dis
```

どちらのコマンドも、外部から入力の読み取り時刻を指定する回路（`sample-equivalent`）を生成します。リセット解除後、`sample_enable` がHighのとき、`clk` の立ち上がりで同期済みの `sampled_gpio` を読み込み、前回の処理結果を `pad_data`（出力値）と `pad_oe`（出力許可）に反映します。読み取り間隔は固定されていません。

### ULX3Sに組み込むコアの違い

- **カウンタ**　上のアセンブリ版の `counter.dis` から生成する `build/counter/deploy/core.sv` は[同梱のコア](../examples/counter_capture_8bit/fpga/core.sv)と一致します。READMEのC版とは [top.sv](../examples/counter_capture_8bit/fpga/top.sv) と [pins.lpf](../examples/counter_capture_8bit/fpga/pins.lpf) を共用します。入力を読み取る周期は50 µsで、出力先はJ1-11～18の外付けLEDです。
- **PDM**　[top.sv](../examples/serial_pdm_8bit/fpga/top.sv) は同期と分周を内蔵したコアを使います。[同梱のコア](../examples/serial_pdm_8bit/fpga/core.sv)か、[再現手順2で時間条件を検証したコア](#timed)を指定します。上の汎用RTLをそのまま接続することはできません。

`deploy` の出力を[合成・配置配線](#bitstream)して、ULX3Sに書き込む `top.bit` を作ります。

<a id="project-settings"></a>

## 自分のBIOプログラムを使う

**WSLのBash**　[CLIをインストール](SETUP.md#install-cli)し、リンク後の機械語と命令を含む `.dis` を用意します。例えば `sensor.dis` なら、`bio2rtl spec sensor.dis` を実行し、`build/sensor/spec/report.html` を開きます。**Verification and limitations → Unresolved behavior** で、解析できなかった処理を確認します。

### 設定ファイルが必要になるとき

- **機能を調べる、汎用RTLを作る**　`spec` は `.dis` だけで実行できます。BIOが一定の周期（Quantum）でGPIOを読み、1周期ごとの処理を抽出できる場合は、`bio2rtl deploy sensor.dis` で汎用RTLも生成できます。GPIO番号と入出力方向は機械語から取得します。信号名は既定で `GPIO1` などになり、[設定ファイル](TOML.md)の `[pins]` で一部だけ変更できます。
- **時間条件を指定する**　基準クロックと分周数はホスト側で決まります。`check` で設定を確認し、`build` でTR-1umに変換します。時間等価性を検証する `deploy` には、設定に加えて [`--timing-evidence` で渡す検証データ](#timed)が必要です。
- **外部信号をクロックに使う、特殊な入出力セルを選ぶ**　[詳細形式のTOML](TOML.md)で実際の接続と動作条件を指定します。

[カウンタの設定ファイル](../examples/counter_capture_8bit/project.toml)には、次の3項目だけを指定しています。

```toml
mode = "timing-equivalent"
clock_hz = 25000000
divider = 1250
```

`timing-equivalent` を選ぶと、入力を読み取る時刻と出力を更新する時刻まで検証します。基準クロック `clock_hz` を `divider` で割ると、入力を読み取る周波数になります。カウンタは25 MHz ÷ 1,250で20 kHz（50 µsごと）、[直列PDM](../examples/serial_pdm_8bit/project.toml) は25 MHz ÷ 512で約48.83 kHz（20.48 µsごと）です。

`project.toml` を使うときは `-c project.toml` を付けます。省略すると、最初に `.dis` を置いたディレクトリ、次にコマンドを実行したディレクトリで `bio2rtl.toml` を探します。デモに同梱した `project.toml` は自動適用されません。

<a id="rebuild"></a>

## ソースから再現する

同梱ファイルで実機を試す場合は、この節を省略できます。ソースから作り直す場合は、[工程別の追加ツール](SETUP.md#tools)を準備し、WSLのリポジトリ直下で作業します。

- **手順1だけ**なら、通常のUbuntu WSLでシミュレーションや再アセンブルができます。
- **手順2以降**は `bio2rtl build` を使うため、手順1からISHI会のWSLを推奨します。手順2の後は、FPGAなら手順3、Xschemなら手順4に進みます。回路図を開くだけなら手順3は不要です。

各手順で `$OUT` などの変数を引き継ぎます。**同じWSLのBashを開いたまま**進め、エラーが出たらその段階で止めます。

<a id="sim"></a>

### 1．WSLで同梱の機械語を公式シミュレータにかける

**WSLのBash**　[bio2rtlのビルド](#build-cli)と[シミュレーション用ツールの準備](SETUP.md#tools)を済ませます。初回だけ [bio-sim](https://github.com/baochip/bio-sim) を取得してビルドします。

```bash
git clone https://github.com/baochip/bio-sim.git build/practical-bio-sim
git -C build/practical-bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C build/practical-bio-sim build
```

**次の2つのうち、試すデモのブロックだけを実行します。** 同梱ファイル、試験データ、時間検証用の分周数をまとめて選びます。

**カウンタ**

```bash
NAME=counter_capture_8bit
LISTING=counter.dis
VECTORS=sequence.csv
Q=1250
```

**直列PDM**

```bash
NAME=serial_pdm_8bit
LISTING=serial_pdm.dis
VECTORS=vectors.json
Q=512
```

**ここからは両デモ共通です。** `OUT` は実行ごとに新しく作ります。`check` で手順2の設定を読み込めることを確認します。ここでのシミュレーションはDabaoの転送設定に合わせ、両デモとも25 MHzを500分周します。変数 `Q` は手順2で使います。

```bash
export BIO_SIM="$PWD/build/practical-bio-sim"
export BIO2RTL="$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")"
D="examples/$NAME"
mkdir -p build
OUT="$(mktemp -d "$PWD/build/$NAME.XXXXXX")"
echo "$OUT"
INPUT="$D"
"$BIO2RTL" check "$INPUT/$LISTING" -c "$D/project.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb" --divider 500 --quantum-hz 50000
```

`CONFIG PASS` の後に、カウンタでは `574 settled DATA/OE observations matched`、PDMでは `286 settled DATA/OE observations matched` と表示されることを確認します。出力値（DATA）と出力の有効・無効（OE）を照合した結果です。ログは `$OUT/apb/official.log` にあります。**同梱版を使う場合は、そのまま手順2に進めます。**

**WSLでアセンブリから作り直す場合**は、RV32I対応のGNU binutils（Ubuntuの `binutils-riscv64-linux-gnu`）を追加し、次を実行します。

```bash
INPUT="$OUT/assembly"
LISTING=program.dis
python3 examples/assemble_bio.py "$D/program.S" "$BIO_SIM" "$INPUT"
cmp "$D/program.bin" "$INPUT/program.bin"
```

未変更のデモなら `linked_errors` は空で、`cmp` は何も表示せずに終了します。続いて次のコマンドを実行すると、新しい `program.dis` と `program.bin` を検査できます。手順2以降も新しいファイルを使います。プログラムを変更した場合は、期待値と端子割り当ても再確認します。

```bash
"$BIO2RTL" check "$INPUT/$LISTING" -c "$D/project.toml"
python3 examples/simulate_demo.py "$INPUT/program.bin" "$D/$VECTORS" \
  "$BIO_SIM/build/bio_sim" "$OUT/apb-reassembled" --divider 500 --quantum-hz 50000
```

**再アセンブルした機械語をDabaoで試す場合**　`cmp` で同梱版との一致を確認してから、WSLで `cp "$INPUT/program.bin" /mnt/c/bio-demo/demo-program.bin` を実行します。WindowsのPowerShellで `C:\bio-demo` に移動し、[カウンタ](../README_ja.md#bio-upload)または[PDM](../examples/serial_pdm_8bit/README.md#pdm-test)の転送コマンドの `--code` の引数だけを `.\demo-program.bin` に差し替えます。

<a id="timed"></a>

### 2．WSLでIC配線を照合し、TR-1umの回路と時間条件を検証したRTLを生成する

**WSLのBash（ISHI会の環境を推奨）**　手順1の変数を使います。配線表の照合では `3 packages matched` または `5 packages matched` を確認します。

```bash
"$BIO2RTL" spec "$INPUT/$LISTING" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

[SATとABCが使えるYosys、Verilator、Make、C++コンパイラ](SETUP.md#tools)を用意します。TR-1umの回路を生成する `bio2rtl build` には、Ubuntu 24.04のYosys 0.33（`/usr/bin/yosys`）を指定します。次に、公式BIOのRTLを使って、命令の実行とGPIOの動作に関する検証データを作ります。`deploy` は[デモごとの時間設定](#project-settings)と検証データを照合し、入力を読み取る時刻と出力を更新する時刻を検証します。

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  "$BIO2RTL" build "$INPUT/$LISTING" -c "$D/project.toml" --build-dir "$OUT/mapped"
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$INPUT/$LISTING" "$OUT/mapped" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$INPUT/$LISTING" -c "$D/project.toml" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

`$OUT/timed/core.sv` と `$OUT/timed/report.json` を確認します。両デモのアセンブリ版の `levels` の期待値はL1～L3がPASS、L4がUNKNOWNです。`$OUT/mapped` には構造化Verilog、SPICE、Xschemの回路図が入ります。

<a id="bitstream"></a>

### 3．WSLでULX3S用のビットストリームを作る

**手順2と同じWSLのBash**　手順2に加え、[nextpnr-ecp5とProject Trellisのecppack](SETUP.md#tools)を使います。カウンタのボード用回路は入力の同期と分周を担当します。**カウンタの場合だけ**次の2行を実行し、この回路に接続するコアを作ります。

```bash
"$BIO2RTL" deploy "$INPUT/$LISTING" -o "$OUT/sample"
CORE="$OUT/sample/core.sv"
```

**PDMの場合**は手順2で同期と分周を含むコアを生成済みです。

```bash
CORE="$OUT/timed/core.sv"
```

以下のコマンドは両デモで共通です。`$D/fpga/top.sv` がコアと基板の信号を接続し、`$D/fpga/pins.lpf` が各信号の物理端子を指定します。直列PDMの出力先は基板上のLED0（B2）です。

```bash
mkdir -p "$OUT/fpga"
cp "$CORE" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' > synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json --write routed.json > route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
sha256sum "$OUT/fpga/top.bit" "$D/fpga/top.bit"
```

使用資源と配置配線後の推定最高周波数は `route.json` に、実際の配置配線は `routed.json` に記録されます。カウンタでは後者を[12端子の照合](../examples/counter_capture_8bit/README.md#check-pins)に使います。使用したツールの版とハッシュを記録してください。

**生成したビットストリームを試す場合**　WSLで `cp "$OUT/fpga/top.bit" /mnt/c/bio-demo/demo-top.bit` を実行します。ULX3SをFTDI側USBで接続し、WindowsのPowerShellでOSS CAD Suiteを起動します。

```powershell
C:\Tools\oss-cad-suite\start.bat
```

起動したコマンドプロンプトで書き込みます。

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\demo-top.bit
```

<a id="schematic"></a>

### 4．ISHI会のWSLでTR-1umの回路図をXschemで開き、配線を照合する

**手順2と同じWSLのBash** で、[XschemとTR-1umのPDK](SETUP.md#pdk)を確認します。元の `.dis` のファイル名から、今回生成した回路の名前を決めます。

**WSLのBashで続行**　Xschemが回路図から書き出すSPICEと、bio2rtlが生成したSPICEを比較し、回路図を開きます。

```bash
CORE_NAME="${LISTING%.dis}_core"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/$CORE_NAME.spice" "$OUT/mapped/xschem/$CORE_NAME.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
```

`status` が `PASS` で、`checked_terminals` はカウンタが1,901、PDMが1,961です。これはセルの端子と配線の照合結果です。
