# bio2rtl — Baochip Hackathon 2026

[English](README.md)

**bio2rtlは、BaochipのBIOで動かしたプログラムを、FPGA用のSystemVerilogやTR-1umの標準セル回路に変換します。** BIOはメインCPUとは独立して端子を読み書きするプログラマブルな入出力回路です。部品選定機能の **bio2spec**（`bio2rtl spec`）は、同じ機械語から回路の機能と必要な端子を調べ、**市販ICの組み合わせやマイコンの候補**を示します。

以下、このツールの基本的な使い方と活用方法について、デモを通して解説します。

## 解説動画

[https://www.youtube.com/watch?v=G8dgRv0rvxQ](https://www.youtube.com/watch?v=G8dgRv0rvxQ)

Dabao Hackathon提出用の動画で、8ビットカウンタのデモを実際に動かす手順を紹介しています。

## デモ　8ビットカウンタの値をLEDに表示する

8個のLEDにカウンタの値を表示します。COUNTパルスを6回受信した後にCAPTUREを受信すると、LEDの表示は6になります。さらにCOUNTパルスを3回受信してもLEDの表示は6のままで、次のCAPTUREで9に変わります。

DabaoのBIOで動作を確かめたら、BIOを停止します。**同じ8個のLEDを、まずFPGAに、次にbio2specが提案した市販ICの回路につなぎ替えます。** DabaoのメインCPUから各回路に同じ信号を送り、表示が同じ順に変わるか確かめます。

<a id="environment"></a>

### WindowsでWSL 2を準備する

BIOのコンパイルと回路生成には **WSLのBash**、Dabaoへの書き込みには **WindowsのPowerShell**、Dabaoの操作には **Tera Term**、FPGAへの書き込みには **OSS CAD Suiteのコマンドプロンプト** を使います。Linuxでの作業は同じWSLで進めてください。

**手順4の市販IC回路生成までなら、通常のUbuntu WSLで進められます。** 管理者のPowerShellで `wsl --install -d Ubuntu` を実行し、必要に応じて再起動します。Ubuntuを開いてユーザー名とパスワードを設定したら、手順1に進みます。導入済みなら `wsl -d Ubuntu` で起動します。

**手順5でTR-1umの回路図も作る場合は、Xschemが入った[ISHI会](https://ishi-kai.org/)のWSLイメージを推奨します。**

インストールの詳細は、[ISHI会の配布ページ](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image)を参照してください。必ず **OpenSUSI-TR10 (Tokai Rika)** のWSL版を選択してください。

<a id="get-files"></a>

## 1. bio-simでmain.cからBIOプログラムを生成する

**WSLのBash** で必要なツールを入れます。

```bash
sudo apt update
sudo apt install -y git curl build-essential python3-venv binutils-riscv64-linux-gnu
```

このWSLにRustが入っていなければ、次を実行して標準設定でインストールします。

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

提出ブランチを取得し、どのディレクトリからでも `bio2rtl` を実行できるようにします。

```bash
cd ~
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd ~/bio2rtl
cargo install --locked --path . --bin bio2rtl
bio2rtl --version
```

公式のbio-simと、Cのビルドに使うZigを用意します。

```bash
cd ~
git clone https://github.com/baochip/bio-sim.git
cd ~/bio-sim
git checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
python3 -m venv .venv
.venv/bin/python -m pip install ziglang==0.16.0
```

カウンタの `main.c` をbio-simの `sw/counter/` に置き、ビルドします。

```bash
cd ~/bio-sim/sw
mkdir counter
cp ~/bio2rtl/examples/counter_capture_8bit/bio_sim/main.c counter/
../.venv/bin/python -m ziglang build -Dmodule=counter
ls counter/counter.{rs,bin,dis}
```

| 生成ファイル | 用途 |
|---|---|
| `counter.rs` | Xousに組み込むためのアセンブリマクロ。今回は使用しません。 |
| `counter.bin` | DabaoのBIOに転送する機械語 |
| `counter.dis` | 同じ機械語と逆アセンブル結果。手順3～5でbio2rtlに渡します。 |

以降は `~/bio-sim/sw/counter/` に生成したファイルを使います。Windows側の作業用に新しい `C:\bio-demo` を作り、機械語とメインCPU用の試験コマンドをコピーします。

```bash
mkdir -p /mnt/c/bio-demo
cp ~/bio-sim/sw/counter/counter.bin /mnt/c/bio-demo/
cp -R ~/bio2rtl/examples/dabao-console/replacement/apps-dabao /mnt/c/bio-demo/
```

<a id="dabao"></a>

## 2. DabaoでBIOの動作を確かめる

DabaoのメインCPUで動く `dabao-console` から試験信号を出し、ジャンパ線でBIOに入力します。メインCPU用のファームウェアと、BIOで動くカウンタを順に書き込みます。

<a id="xous-console"></a>

### 試験コマンドを追加したXousをDabaoに書き込む

Windowsに [Git](https://git-scm.com/downloads/win)、[Rust安定版](https://rustup.rs/)（MSVCとC++ビルドツール）、[Python 3.11以降](https://www.python.org/downloads/windows/) を入れます。**PowerShell** でpipxを導入します。

```powershell
py -m pip install --user pipx
py -m pipx ensurepath
```

PowerShellを開き直し、Xousのフォークと署名に使う公式タグを取得します。

```powershell
cd C:\bio-demo
git clone --branch fix/dabao-bio-upload --single-branch https://github.com/doraneko94/xous-core.git
cd xous-core
git fetch --tags https://github.com/betrusted-io/xous-core.git dev
git checkout --detach 13140b2150d0ebbfe246316aa3c80c115b2e9425
```

**エクスプローラー**で `C:\bio-demo\apps-dabao` フォルダを `C:\bio-demo\xous-core` 直下にコピーします。既存の `apps-dabao` に統合し、同名の `test.rs` を上書きします。ここで追加される `counter.rs` と `serialpdm.rs` はメインCPUの試験用です。手順1で生成した同名の `counter.rs` はコピーしません。

<a id="xous-build"></a>

同じPowerShellの `C:\bio-demo\xous-core` でビルドします。Xous用ツールの導入を求められたら画面の案内に従います。

```powershell
cargo xtask dabao dabao-console
```

<a id="xous-flash"></a>

1. Dabaoから配線を外し、**PROG** を押しながらUSBでPCにつなぎます。
2. `C:\bio-demo\xous-core\target\riscv32imac-unknown-xous-elf\release` の **`loader.uf2`、`xous.uf2`、`apps.uf2`** をまとめて **BAOCHIP** ドライブにドラッグ＆ドロップします。
3. コピー完了後にドライブを安全に取り外し、USBをつないだまま **PROG** を押します。

<a id="bio-loader"></a>

### カウンタをBIOに転送する

**PowerShell** でbio-loaderを入れます。pipxで導入済みなら `install` の直後に `--force` を加えます。

```powershell
cd C:\bio-demo
pipx install "git+https://github.com/doraneko94/bio-loader.git@65b53254c126c10c66263656139eb51b200167ed"
```

<a id="bio-upload"></a>

デバイスマネージャーの「ポート（COMとLPT）」でDabaoのポート名を調べます。以降の `COM7` はすべてその名前に置き換えます。配線を外し、Tera Termなどでこのポートを開いていれば切断します。次のコマンドで手順1の `counter.bin` を転送します。

```powershell
bio-loader --port COM7 --code .\counter.bin --quantum 50KHz --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11
```

<a id="demo-1-counter-with-capture-register"></a>

### 配線して表示を確かめる

`Reload complete` が表示されたらUSBを抜き、Dabao上で次の3組をジャンパ線でつなぎます。デモ中は同じ端子を使うSD、QSPI、I²Cを停止します。

| 信号 | メインCPU出力 | BIO入力 |
|---|---|---|
| COUNT（数える） | PB5 | PB1 |
| CAPTURE（表示を更新） | PC12 | PB2 |
| RESET（計数値と表示をクリア） | PB11 | PB3 |

低電流LEDを8個使います。各出力から **2.2 kΩの抵抗を1本ずつ** 経由してLEDのアノードにつなぎ、カソードをGNDにつなぎます。D0が最下位ビットです。

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 |
|---|---|---|---|---|---|---|---|---|
| BIO出力 | PC11 | PC10 | PC8 | PC7 | PC3 | PC2 | PC1 | PC0 |

<a id="counter-test"></a>

### Tera Termでカウンタを操作する

1. Windowsに [Tera Term](https://github.com/TeraTermProject/teraterm/releases) をインストールします。USBをつなぎ直し、Dabaoが起動したらTera Termを開きます。
2. 「新しい接続」で「シリアル」を選び、Dabaoのポート（例 `COM7`）に接続します。
3. 「設定」→「シリアルポート」で、bio-loaderと同じ `1000000` bps、8ビット、パリティなし、ストップビット1、フロー制御なしに設定します。「設定」→「端末」で改行の受信を `AUTO`、送信を `LF` にします。

**Tera Term** で次のコマンドを入力してEnterを押します。Dabaoに保存したプログラムがBIOに再ロードされます。

```text
bio reload
```

<a id="counter-commands"></a>

**`BIO load successful`** が表示されたら、Tera Termで次のコマンドを1行ずつ入力します。最初の `reset` でメインCPUが試験用の端子を確保します。

| コマンド | 計数値 | LED表示（16進数） | 点灯するLED |
|---|---:|---|---|
| `test counter reset` | 0 | `00` | なし |
| `test counter count 6` | 6 | `00` | なし |
| `test counter capture` | 6 | `06` | D1、D2 |
| `test counter count 3` | 9 | `06` | D1、D2 |
| `test counter capture` | 9 | `09` | D0、D3 |
| `test counter reset` | 0 | `00` | なし |
| `test close` | — | 端子を解放 | — |

<a id="recovery"></a>

**FPGAに切り替える準備をします。** `test close` はメインCPUの試験用端子を解放します。`Released` が返ったら、同じTera Termで次を実行します。

```text
bio clear
```

**`CLEAR`** が返ると、BIOが停止し、次に電源を入れてもカウンタは自動起動しません。エラーが出たら、失敗したコマンドを再実行して応答を確認します。Tera Termを切断し、DabaoのUSBを抜きます。

<a id="demo-fpga"></a>

## 3. SystemVerilogを生成し、FPGAで動作を確かめる

ULX3S（ECP5-85K、v3.0.8またはv3.1.8）で、パルスの計数、値の保持、8個のLEDの制御を行います。DabaoはメインCPUからCOUNT、CAPTURE、RESETの3信号だけを送ります。

### WSLでカウンタのSystemVerilogを生成する

手順1で `bio2rtl` をインストールした **WSLのBash** を開きます。

```bash
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
cd ~/bio-sim/sw/counter
cp ~/bio2rtl/examples/counter_capture_8bit/project.toml .
cp ~/bio2rtl/examples/counter_capture_8bit/fpga/pins.lpf .
bio2rtl deploy counter.dis -c project.toml --firmware counter.bin
```

`deploy` は `build/counter/deploy/core.sv` にカウンタ回路を生成します。`--firmware counter.bin` を付けると、生成前に `counter.dis` の機械語とDabaoに転送したファイルを照合します。

### クロックとピン配置を確認する

コピーした2つのファイルは、このデモの配線ならそのまま使えます。

| ファイル | 指定する内容 |
|---|---|
| [project.toml](examples/counter_capture_8bit/project.toml) | 入力を読む周期と、BIOのGPIO番号に対応する信号名 |
| [pins.lpf](examples/counter_capture_8bit/fpga/pins.lpf) | 信号ごとのFPGAの物理端子と入出力規格（`LVCMOS33`） |

`project.toml` の内容は次のとおりです。

```toml
mode = "sample-equivalent"
clock_hz = 25000000
divider = 500

[inputs]
COUNT = 1
CAPTURE = 2
RESET = 3

[outputs]
led = [16, 17, 18, 19, 23, 24, 26, 27]
```

`COUNT = 1` でGPIO1に対応する入力を `COUNT` と名付けます。`led` の配列は最下位ビットから順に並べます。先頭のGPIO16が `led[0]`（D0）、末尾のGPIO27が `led[7]`（D7）です。

`deploy` が生成する `core.sv` には、起動時の初期化、入力の2段同期、分周器、カウンタ、表示用レジスタが入っています。トップモジュールは `counter` です。`clk` の25 MHzを500分周し、20 µsごとに入力を読みます。

`pins.lpf` の `LOCATE COMP "led[0]" SITE "C10";` は、最下位ビットの出力をFPGAの **C10** に割り当てます。基板上でC10につながる **J1-11（GN3）** が、D0の抵抗の接続先です。

ピン配置だけを変える場合は、`~/bio-sim/sw/counter/pins.lpf` の `SITE` を変更し、次の合成・配置配線からやり直します。`core.sv` は再利用できます。

### OSS CAD SuiteのLinux版をダウンロードして展開する

初回だけ、**WSLのBash** で次を実行します。Linux x64版をホームディレクトリに保存し、`~/oss-cad-suite` に展開します。

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

### ULX3S用に合成・配置配線する

**同じWSLのBashで、最初の `(` から最後の `)` までまとめて実行します。** 合成するのは `core.sv` だけです。Yosysで `-top counter` を指定し、nextpnrで `pins.lpf` に従って配置配線します。`)` で検索パスは元に戻ります。

```bash
(
  set -e
  export PATH="$HOME/oss-cad-suite/bin:$PATH"
  command -v yosys nextpnr-ecp5 ecppack

  cd ~/bio-sim/sw/counter
  mkdir -p build/counter/ulx3s
  cp build/counter/deploy/core.sv pins.lpf build/counter/ulx3s/
  cd build/counter/ulx3s
  yosys -p 'read_verilog -sv core.sv; synth_ecp5 -top counter -json synth.json'
  nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 \
    --json synth.json --lpf pins.lpf --textcfg counter.config --report route.json --write routed.json
  ecppack --compress counter.config counter.bit
  cp counter.bit /mnt/c/bio-demo/
)
```

最後の `cp` で、ULX3Sに書き込む **`counter.bit`** をWindowsの `C:\bio-demo` にコピーします。

### Windowsで書き込みツールを準備する

初回だけ、**WindowsのPowerShell** でOSS CAD SuiteのWindows x64版を `C:\bio-demo` にダウンロードし、`C:\Tools` に展開します。

```powershell
cd C:\bio-demo
curl.exe -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-windows-x64-20261214.tgz
New-Item -ItemType Directory -Path C:\Tools -Force
tar.exe -xzf .\oss-cad-suite-windows-x64-20261214.tgz -C C:\Tools
```

### 8個のLEDをDabaoからULX3Sに移す

**両基板の電源を切ります。** Dabaoのジャンパ線3本（PB5–PB1、PC12–PB2、PB11–PB3）を外します。LEDと各2.2 kΩの抵抗はそのまま使います。抵抗からDabaoに伸びる8本の線を、表のとおりULX3SのJ1に差し替えます。

J1の番号は基板上のパッド番号で、四角いパッドが1番です。直立型のオスヘッダーの番号とは奇数と偶数が入れ替わるので、**GN/GPの信号名**も照合してください。Bank 0は3.3 V設定（RV3接続、RV2開放）で使います。

| LED | 外す端子（Dabao） | つなぐ端子（ULX3S） | `pins.lpf` の `SITE` |
|---|---|---|---|
| D0 | PC0 | J1-11 GN3 | C10 |
| D1 | PC1 | J1-12 GP3 | B9 |
| D2 | PC2 | J1-13 GN4 | A8 |
| D3 | PC3 | J1-14 GP4 | A7 |
| D4 | PC7 | J1-15 GN5 | B8 |
| D5 | PC8 | J1-16 GP5 | C8 |
| D6 | PC10 | J1-17 GN6 | C7 |
| D7 | PC11 | J1-18 GP6 | C6 |

LEDのカソード、ULX3SのJ1-4（GND）、DabaoのGNDを共通にします。電源のプラス側同士や出力同士はつなぎません。試験信号3本は、両基板に給電するまで外しておきます。

### WindowsからULX3Sに書き込む

ULX3SのFTDI側USBをPCにつなぎ、**PowerShell** で次の1行を実行します。OSS CAD Suiteのコマンドプロンプトが起動します。

```powershell
C:\Tools\oss-cad-suite\start.bat
```

**起動したコマンドプロンプト** でFPGAを検出します。

```bat
openFPGALoader -b ulx3s --detect
```

ECP5-85Kが表示されたら、同じコマンドプロンプトで `counter.bit` をSRAMに書き込みます。

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\counter.bit
```

書き込みが完了したら `exit` でPowerShellに戻ります。**ULX3Sの電源を切るとSRAMの内容が消えるため、USBはつないだままにします。**

### DabaoからFPGAに試験信号を送る

DabaoをUSBで起動します。両基板に給電した状態で、DabaoのメインCPUの出力をULX3SのJ1に直接つなぎます。

| 信号 | DabaoのCPU出力 | ULX3Sの入力 | `pins.lpf` の `SITE` |
|---|---|---|---|
| COUNT | PB5 | J1-6 GP0 | B11 |
| CAPTURE | PC12 | J1-8 GP1 | A10 |
| RESET | PB11 | J1-7 GN1 | A11 |

<a id="compare"></a>

**BIOは停止したままにします。** 機械語の再転送や `bio reload` は行いません。Tera TermでDabaoのCOMポートに再接続し、次のコマンドを1行ずつ実行します。

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

外付けLEDの期待値は手順2と同じ **`00 → 00 → 06 → 06 → 09 → 00`** です。`count 3` の直後もD1とD2が点灯し、次の `capture` でD0とD3に切り替わることを確認します。

BIOとFPGAのサンプリング周波数はどちらも50 kHzです。入力を読み取る瞬間は異なるため、各操作後に落ち着いた表示を比較します。

`Released` を確認してTera Termを切断します。両基板に給電したまま試験信号3本を外し、両方の電源を切ってからLEDの8本と共通GNDをULX3Sから外します。

<a id="demo-ic"></a>
<a id="reports"></a>

## 4. bio2specのレポートから市販ICを選び、実際に組んで確かめる

**WSLのBash** でカウンタを解析し、生成先をエクスプローラーで開きます。

```bash
cd ~/bio-sim/sw/counter
bio2rtl spec counter.dis
(cd build/counter/spec && explorer.exe .)
```

ブラウザで `report.html` を開き、**Discrete IC solutions** で3個のICを使う構成を選びます。**Physical wiring diagram** に表示される `GPIO1`、`GPIO2`、`GPIO3` は、順に **COUNT、CAPTURE、RESET** です。`clear_n` はIC回路内でRESETを反転した信号です。

**BIOは停止したまま、ULX3Sから外した8個のLEDと抵抗を市販ICの回路に移します。** Dabaoは引き続き試験信号だけを送ります。

### 3個のICに電源をつなぐ

電源を切ったままブレッドボードに次のDIP品を置き、表に従って電源とGNDを配線します。GNDはDabaoと共通にします。**各ICの電源ピンとGNDピンの間に、100 nFのセラミックコンデンサを1個ずつ**、ICのすぐ近くに置きます。

| 部品 | 役割 | 3.3 V | GND |
|---|---|---:|---:|
| U1 SN74HC393N | F1。COUNTの立ち下がりで1ずつ数える | 14 | 7 |
| U2 SN74HC273N | F2。CAPTUREの立ち上がりで計数値を取り込み、表示を保持する | 20 | 10 |
| U3 SN74HC04N | RESETの極性を反転する | 14 | 7 |

<a id="ic-control"></a>

### COUNT、CAPTURE、RESETの配線を準備する

先にIC側を配線します。**DabaoのCPU出力は、DabaoとIC回路の両方に給電してからつなぎます。** レポートの `SN74HC393N#1.1` は、表の `U1.1`（U1の1番ピン）です。

| レポート | 信号 | DabaoのCPU出力 | IC入力 | 10 kΩ抵抗の接続先 |
|---|---|---|---|---|
| GPIO1 | COUNT | PB5 | U1.1 | 3.3 V |
| GPIO2 | CAPTURE | PC12 | U2.11 | GND |
| GPIO3 | RESET | PB11 | U1.2、U1.12、U3.1 | GND |

各信号線と右端の接続先との間に10 kΩの抵抗を1本ずつ入れます。RESETはU1の2番と12番、U3の1番を同じ線につなぎ、そこからGNDへ抵抗を1本つなぎます。

### U3でRESETを反転し、U2に送る

**U3の2番ピン（出力）をU2の1番ピン（入力）に直結します。** この線が `clear_n` です。Dabaoにはつなぎません。

U1はHighで、U2はLowでリセットされます。`test counter reset` を実行すると、RESETがHighになってU1の計数値が0になります。U3がRESETを反転して `clear_n` をLowにするので、U2の表示も0になります。通常時はRESETがLow、`clear_n` がHighです。

U3の未使用入力（3、5、9、11、13番）はGNDにつなぎ、未使用出力（4、6、8、10、12番）は開放します。

### カウンタと表示用レジスタをつなぐ

レポートの `count0`～`count7` は、U1からU2へ計数値を渡す8本です。各行のU1出力とU2入力を直結します。**`count3` はU1の6番をU2の8番とU1の13番の両方につなぎます。** これで下位4ビットの桁上がりが上位段に伝わります。

| U1からU2への信号 | U1出力 | U2入力 | U2出力 | レポートの出力名 | LED |
|---|---:|---:|---:|---|---|
| count0 | 3 | 3 | 2 | GPIO16 | D0 |
| count1 | 4 | 4 | 5 | GPIO17 | D1 |
| count2 | 5 | 7 | 6 | GPIO18 | D2 |
| count3 | 6 | 8 | 9 | GPIO19 | D3 |
| count4 | 11 | 13 | 12 | GPIO23 | D4 |
| count5 | 10 | 14 | 15 | GPIO24 | D5 |
| count6 | 9 | 17 | 16 | GPIO26 | D6 |
| count7 | 8 | 18 | 19 | GPIO27 | D7 |

ULX3SのJ1-11～18から外したD0～D7の抵抗側の線を、表の **U2出力** につなぎます。各LEDの2.2 kΩ抵抗はそのまま使い、カソードは共通GNDにつなぎます。`GPIO16` などは元のBIOでの出力名です。DabaoでLEDをつないでいた端子は空けておきます。

### 市販ICでLEDの表示を確かめる

IC回路に3.3 Vを供給し、DabaoをUSBで起動します。**PB5をCOUNT、PC12をCAPTURE、PB11をRESET** につなぎます。Tera TermでDabaoのCOMポートに再接続し、次のコマンドを1行ずつ実行します。

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

LEDの表示が **`00 → 00 → 06 → 06 → 09 → 00`** と変われば、手順2、3と同じ動作です。`Released` を確認してTera Termを切断し、試験信号3本を外してから電源を切ります。

<a id="demo-asic"></a>

## 5. TR-1umの回路図を生成してXschemで開く（任意）

手順3と同じWSL・ユーザーで **Bash** を開き、`counter.dis` と `project.toml` をそのまま使います。TR-1umの回路にはカウンタの `RESET` とは別に、回路全体を初期化する `chip_reset` 端子が付きます。FPGAのピン配置を指定した `pins.lpf` は使いません。

標準セルへの変換と等価性検証には、手順3で展開したOSS CAD SuiteのYosysを使います。

```bash
cd ~/bio-sim/sw/counter
"$HOME/oss-cad-suite/bin/yosys" -V &&
BIO2RTL_PROOF_YOSYS="$HOME/oss-cad-suite/bin/yosys" \
  bio2rtl build counter.dis -c project.toml --build-dir build/counter/tr1um
```

`READY:` に `counter_core.sch` のパスが表示されたら、回路図の生成は完了です。

XschemでTR-1umのセルを参照するには、`$PDK_ROOT/libs.tech/xschem` または `$PDK_ROOT/$PDK/libs.tech/xschem` が必要です。**PDKが未導入の場合だけ**、次の3行を実行します。

```bash
git clone https://github.com/OpenSUSI/TR-1um.git ~/bio-demo-pdk
git -C ~/bio-demo-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$HOME/bio-demo-pdk"
```

次のコマンドで今回生成した `counter_core.sch` を開きます。カウンタと表示用レジスタが、どの標準セルで構成されているかを確認できます。

```bash
cd ~/bio-sim/sw/counter/build/counter/tr1um/xschem
bash ~/bio2rtl/examples/prepare_demo_xschem.sh .
xschem --rcfile xschemrc.bio2rtl counter_core.sch
```

<a id="demo-2-serial-input-pulse-density-modulator"></a>
<a id="pdm-test"></a>
<a id="pdm-commands"></a>

## 直列入力型8ビットPDMのデモ

設定値に応じてパルスの密度を変え、LEDを調光します。カウンタと同様に、外付けLED 1個と2.2 kΩ抵抗を **DabaoのPC0 → ULX3SのJ1-11（GN3、C10）→ HC175の2番ピン** の順に移します。ファイルは [examples/serial_pdm_8bit/](examples/serial_pdm_8bit/) にあります。

| 用途 | ファイル |
|---|---|
| bio-sim用のCソース | `bio_sim/main.c` |
| 3段階の配線と操作 | [README.md](examples/serial_pdm_8bit/README.md) |
| FPGA・TR-1umの共通設定とULX3Sのピン配置 | `project.toml`、`fpga/pins.lpf` |
| 市販ICの配線と試験データ | `wiring.md`、`vectors.json` |

<a id="rebuild"></a>
<a id="demo-bio2spec"></a>
<a id="portable-rtl"></a>
<a id="project-settings"></a>

## 自分のBIOプログラムを使う

**WSLのBash** で、例えば `~/bio-sim/sw/my_bio/main.c` を用意します。リンク後の機械語を含む `.dis` がある場合は、そのディレクトリで必要な `bio2rtl` コマンドから始められます。

```bash
cd ~/bio-sim/sw
../.venv/bin/python -m ziglang build -Dmodule=my_bio
cd my_bio
bio2rtl spec my_bio.dis
bio2rtl deploy my_bio.dis
```

- `spec` は `build/my_bio/spec/` にHTML、JSON、SVGを出力します。
- 設定なしの `deploy` は、外部から `sample_enable` で入力の取得時刻を指定する汎用コアを `build/my_bio/deploy/core.sv` に生成します。`--firmware my_bio.bin` で機械語を照合できます。データが省略された逆アセンブルでは、同名の `.bin` も隣に置きます。
- 出力先に以前の結果が残っている場合は、`spec` または `deploy` に `-o NEW_DIRECTORY` を付けます。

**FPGAの入出力まで生成する場合**は、手順3の `project.toml` でクロックと分周数を変更します。`[inputs]` と `[outputs]` に使用するGPIOを1回ずつ指定し、配列は最下位ビットから並べます。双方向端子や出力の有効・無効を切り替える端子には、データと出力許可を別々に取り出せる汎用コアを使います。

設定を検査し、トップモジュール `my_bio` を含む `build/my_bio/fpga/core.sv` を生成します。ULX3Sでは、信号名に合わせて `pins.lpf` を用意し、手順3と同様に合成・配置配線します。

```bash
bio2rtl check my_bio.dis -c project.toml
bio2rtl deploy my_bio.dis -c project.toml -o build/my_bio/fpga
```

TR-1umの回路図も作る場合は、同じ設定で次を実行します。

```bash
BIO2RTL_PROOF_YOSYS="$HOME/oss-cad-suite/bin/yosys" \
  bio2rtl build my_bio.dis -c project.toml --build-dir build/my_bio/tr1um
```

`project.toml` は `-c` で指定します。省略時に自動で探すファイルは `bio2rtl.toml` です。

両デモの `project.toml` は500分周で、同じ入力列に対する出力を比較します（`sample-equivalent`）。同梱のアセンブリ版の時間等価性を検証する設定は、各デモの `timing.toml` に分けています（カウンタは1,250分周、PDMは512分周）。

<a id="results"></a>

## 対応範囲と今後の開発

| 項目 | 現在できること | 制約・今後の課題 |
|---|---|---|
| bio2rtl | 一定周期でGPIOを読むカウンタ、PDM、PWM、シフトレジスタなどをSystemVerilogやTR-1umの回路に変換します。 | FIFO待ちや外部メモリに依存する処理など、変換できないプログラムがあります。今後の課題は、解析できる命令列と入出力方式を増やすことです。 |
| bio2spec | 機能、端子、内部状態を抽出し、市販ICの構成と配線、マイコンの候補と処理速度の推定値を示します。 | 全体を置き換える構成が見つからない場合があります。候補部品の拡充と速度推定の実測検証が課題です。 |

カウンタと直列PDMは、DabaoのBIO、ULX3S、市販ICの3通りで実機動作を確認しました。カウンタは次のCAPTUREまで表示を保持し、直列PDMは設定値に応じてLEDの明るさが変わります。

実機で使用したのは手順どおりにCから生成した機械語です。同梱のアセンブリ版については、レポートにデジタル比較の結果を区別して示します。[検証記録](docs/VERIFICATION.md#baochip-hackathon-2026)

公開したCの例6件では、ECP5向けの合成とTR-1umへの変換を確認済みです。
