# bio2rtl — Baochip Hackathon 2026

[English](README.md)

**bio2rtlは、BaochipのBIOで動かしたプログラムを、FPGA用のSystemVerilogやTR-1umの標準セル回路に変換します。** BIOはメインCPUとは独立して端子を読み書きするプログラマブルな入出力回路です。部品選定機能の **bio2spec**（`bio2rtl spec`）は、同じ機械語から回路の機能と必要な端子を調べ、市販ICの組み合わせやマイコンの候補を示します。

## デモ　8ビットカウンタの値をLEDに表示する

8個のLEDにカウンタの値を表示します。6回数えてCAPTUREを送ると、表示は6になります。さらに3回数えても表示は6のままで、次のCAPTUREで9に変わります。

まずDabaoのBIOで動作を確かめます。次にBIOを止め、**同じLEDをFPGAにつなぎ替えて**同じ操作を試します。最後に、bio2specが提案した市販ICで回路を組み、BIOと表示を比べます。

> 実機での比較は未検証です。以下のLED表示は期待値です。

<a id="environment"></a>

### WindowsでWSL 2を準備する

コンパイルと回路生成には **WSLのBash**、Dabaoへの書き込みには **WindowsのPowerShell**、Dabaoの操作には **Tera Term**、FPGAへの書き込みには **OSS CAD Suiteのコマンドプロンプト** を使います。Linuxでの作業は同じWSLで進めてください。

**手順4の市販ICまでなら、通常のUbuntuで進められます。** 管理者のPowerShellで `wsl --install -d Ubuntu` を実行し、必要に応じて再起動します。Ubuntuを開いてユーザー名とパスワードを設定したら、手順1に進みます。導入済みなら `wsl -d Ubuntu` で起動します。

**手順5でTR-1umの回路図も作る場合は、Xschemが入ったISHI会のWSLイメージを推奨します。**

1. WSLが未導入なら、管理者のPowerShellで `wsl --install --no-distribution` を実行し、必要に応じて再起動します。
2. [ISHI会の配布ページ](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image)で **OpenSUSI-TR10 (Tokai Rika)** のWSL版を選び、保存先に展開します。
3. `ext4.vhdx` のあるフォルダで通常のPowerShellを開き、次の2行を実行します。登録後もこのファイルは移動せず、次回からは2行目だけで起動します。

```powershell
wsl --import-in-place ISHI-TR10 .\ext4.vhdx
wsl -d ISHI-TR10 -u ishi-kai
```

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

> **開発用のDabaoを使ってください。** 開発者鍵で署名したファームウェアを初めて起動すると、工場出荷時の秘密情報が消去されます。元のファームウェアを書き戻しても復元できません。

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

**エクスプローラー**で `C:\bio-demo\apps-dabao` フォルダを `C:\bio-demo\xous-core` 直下にコピーします。既存の `apps-dabao` に統合し、同名の `test.rs` を上書きします。ここで追加される `counter.rs` と `serialpdm.rs` はメインCPUの試験用です。手順1で生成した `counter.rs` はコピーしません。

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

手順1で `bio2rtl` をインストールした **WSLのBash** を開きます。プロンプトに `(OSS CAD Suite)` と表示されている場合は、同じWSLを新しいタブで開いてください。

```bash
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
cd ~/bio-sim/sw/counter
bio2rtl deploy counter.dis --firmware counter.bin
```

`deploy` は `build/counter/deploy/core.sv` にカウンタ回路を生成します。`--firmware counter.bin` を付けると、生成前に `counter.dis` の機械語とDabaoに転送したファイルを照合します。今回は `project.toml` は不要です。

### ULX3Sのクロックとピン配置を確認する

生成した `core.sv` に、`~/bio2rtl/examples/counter_capture_8bit/fpga/` の2ファイルを組み合わせます。**このデモの配線なら編集は不要です。**

| ファイル | 役割 |
|---|---|
| `core.sv`（生成） | COUNTの立ち下がりを数え、CAPTUREの立ち上がりでその値を記憶します。 |
| [top.sv](examples/counter_capture_8bit/fpga/top.sv) | 3入力を2段で同期し、25 MHzのクロック1,250周期ごとに読み取ります。表示用の8ビットを `led[0]`～`led[7]` に接続します。 |
| [pins.lpf](examples/counter_capture_8bit/fpga/pins.lpf) | クロック、入力3本、LED出力8本の物理端子と入出力規格（`LVCMOS33`）を指定します。 |

例えば `LOCATE COMP "led[0]" SITE "C10";` は、最下位ビットの出力をFPGAの **C10** に割り当てます。基板上でC10につながる **J1-11（GN3）** が、D0の抵抗の接続先です。

ピン配置だけを変える場合は、コピー元の `pins.lpf` で `SITE` を変更し、合成・配置配線からやり直します。`core.sv` は再利用できます。

### OSS CAD SuiteのLinux版をダウンロードして展開する

初回だけ、**WSLのBash** で次を実行します。Linux x64版をホームディレクトリに保存し、`~/oss-cad-suite` に展開します。

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

### ULX3S用に合成・配置配線する

**同じWSLのBashで、最初の `(` から最後の `)` までまとめて実行します。** Yosysで2つの `.sv` を合成し、nextpnrで `--lpf pins.lpf` の指定に従って配置配線します。`)` で検索パスは元に戻ります。

```bash
(
  set -e
  export PATH="$HOME/oss-cad-suite/bin:$PATH"
  command -v yosys nextpnr-ecp5 ecppack

  cd ~/bio-sim/sw/counter
  mkdir -p build/counter/ulx3s
  cp build/counter/deploy/core.sv build/counter/ulx3s/
  cp ~/bio2rtl/examples/counter_capture_8bit/fpga/{top.sv,pins.lpf} build/counter/ulx3s/
  cd build/counter/ulx3s
  yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json'
  nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 \
    --json synth.json --lpf pins.lpf --textcfg top.config --report route.json --write routed.json
  ecppack --compress top.config top.bit
  cp top.bit /mnt/c/bio-demo/counter.bit
)
```

`ecppack` が作った `top.bit` を、最後の `cp` でWindowsの **`C:\bio-demo\counter.bit`** にコピーします。このファイルをULX3Sに書き込みます。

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

BIOは20 µsごと（50 kHz）、FPGAは50 µsごと（20 kHz）に入力を読みます。表示が落ち着いた時点で比較してください。切り替わる時刻まで一致するとは限りません。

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

### Dabaoにカウンタを戻す

手順2の `bio clear` で自動起動を解除したので、ICと比較するために `counter.bin` を再転送します。UF2の再書き込みは不要です。ULX3Sを切り離したままDabaoだけをUSBに接続し、Tera Termを閉じて **PowerShell** で次を実行します。

```powershell
cd C:\bio-demo
bio-loader --port COM7 --code .\counter.bin --quantum 50KHz --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11
```

`Reload complete` が表示されたらDabaoのUSBを抜きます。LEDの抵抗につながる8本を、D0からD7の順に **PC0、PC1、PC2、PC3、PC7、PC8、PC10、PC11** に戻します。

### 3個のICに電源をつなぐ

電源を切り、ブレッドボードに次のDIP品を置きます。ICには3.3 Vを供給し、GNDをDabaoと共通にします。**各ICの電源ピンとGNDピンの間に、100 nFのセラミックコンデンサを1個ずつ**、ICのすぐ近くに置きます。

| 部品 | 役割 | 3.3 V | GND |
|---|---|---:|---:|
| U1 SN74HC393N | F1。COUNTの立ち下がりで1ずつ数える | 14 | 7 |
| U2 SN74HC273N | F2。CAPTUREの立ち上がりで計数値を取り込み、表示を保持する | 20 | 10 |
| U3 SN74HC04N | RESETの極性を反転する | 14 | 7 |

<a id="ic-control"></a>

### Dabaoから3本の信号をBIOとICに分けて送る

手順2のジャンパ線3本を戻し、各信号をICにも分岐します。**同じ行のCPU出力、BIO入力、IC入力をすべてつなぎます。** 例えば、レポートの `SN74HC393N#1.1` はU1の1番ピンです。表では `U1.1` と書きます。

| レポート | 信号 | CPU出力 | BIO入力 | IC入力 | 10 kΩ抵抗の接続先 |
|---|---|---|---|---|---|
| GPIO1 | COUNT | PB5 | PB1 | U1.1 | 3.3 V |
| GPIO2 | CAPTURE | PC12 | PB2 | U2.11 | GND |
| GPIO3 | RESET | PB11 | PB3 | U1.2、U1.12、U3.1 | GND |

各信号線と右端の接続先との間に10 kΩの抵抗を1本ずつ入れます。例えばRESETでは、PB11、PB3、U1の2番と12番、U3の1番を同じ線につなぎ、その線からGNDへ抵抗を1本つなぎます。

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

U2には**比較用の低電流LEDを別に8個**用意します。各出力から2.2 kΩの抵抗を1本ずつ経由してLEDのアノードにつなぎ、カソードをGNDにつなぎます。レポートでU2の出力に付いた `GPIO16` などの名前は、対応するBIO出力を示します。**U2の出力とDabaoの出力は直結しません。**

### BIOと市販ICの表示を比べる

3.3 V電源とDabaoの両方に給電し、**Tera Term** でDabaoのCOMポートに再接続します。`bio reload` を実行し、`BIO load successful` が表示されたら、最初のRESETで両回路を初期化し、各操作の間を空けて表示を比べます。

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

両方の表示が **`00 → 00 → 06 → 06 → 09 → 00`** になれば、計数・保持・リセットの動作が一致しています。`Released` を確認してTera Termで接続を切り、電源を切ります。

<a id="demo-asic"></a>

## 5. TR-1umの回路図を生成してXschemで開く（任意）

手順1で `bio2rtl` を導入した **WSLのBash** で、`counter.dis` から標準セル回路を作ります。25 MHzを500分周し、Dabaoと同じ50 kHzで入力を読む条件を指定します。`sample-equivalent` は、同じ入力列を与えたときの動作を比較するモードです。

**TR-1um用にはUbuntu 24.04のYosys 0.33を使います。** 手順3のOSS CAD Suite版では `unmapped cell $scopeinfo` で止まるため、ここでは `/usr/bin/yosys` を指定します。初回だけ次の2行を実行してください。

```bash
sudo apt update
sudo apt install -y yosys
```

バージョンを確認し、回路図を生成します。

```bash
cd ~/bio-sim/sw/counter
cat > sample.toml <<'EOF'
mode = "sample-equivalent"
clock_hz = 25000000
divider = 500
EOF

/usr/bin/yosys -V &&
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  bio2rtl build counter.dis -c sample.toml --build-dir build/counter/tr1um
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

設定値に応じてパルスの密度を変え、LEDを調光します。PDM版のULX3Sでは基板上のLEDを1個使います。ファイルは [examples/serial_pdm_8bit/](examples/serial_pdm_8bit/) にあります。

| 用途 | ファイル |
|---|---|
| bio-sim用のCソース | `bio_sim/main.c` |
| Dabaoの配線と操作 | `README.md` |
| ULX3S用の接続と端子指定（時間等価版） | `fpga/top.sv`、`fpga/pins.lpf` |
| 市販ICの配線と試験データ | `wiring.md`、`vectors.json` |
| 同梱の `serial_pdm.dis` 用の時間設定 | `project.toml` |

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
- `deploy` は `build/my_bio/deploy/core.sv` を生成します。`--firmware my_bio.bin` を加えると、逆アセンブル結果と転送用の機械語が一致するかも確認します。データが省略された逆アセンブルでは、同名の `.bin` も隣に置きます。
- 出力先に以前の結果が残っている場合は、`spec` または `deploy` に `-o NEW_DIRECTORY` を付けます。

**自分の回路をULX3Sで使う場合**は、手順3を参考に `top.sv` でBIOのGPIO番号と入出力信号を対応させ、`pins.lpf` で各信号にFPGAの物理端子を割り当てます。TOMLの `[pins]` は、BIOのGPIOに信号名を付けるための項目です。

**TR-1umの回路を作る場合**は、手順5と同じYosysを用意し、クロックと分周数を `project.toml` に記入します。次のコマンドで設定を検査して回路を生成します。

```bash
bio2rtl check my_bio.dis -c project.toml
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  bio2rtl build my_bio.dis -c project.toml --build-dir build/my_bio/tr1um
```

`-c` を省いたときに自動で探す設定ファイル名は `bio2rtl.toml` です。

<a id="results"></a>

## 対応範囲と今後の開発

| 項目 | 現在できること | 制約・今後の課題 |
|---|---|---|
| bio2rtl | 一定周期でGPIOを読むカウンタ、PDM、PWM、シフトレジスタなどをSystemVerilogやTR-1umの回路に変換します。 | FIFO待ちや外部メモリに依存する処理など、変換できないプログラムがあります。今後の課題は、解析できる命令列と入出力方式を増やすことです。 |
| bio2spec | 機能、端子、内部状態を抽出し、市販ICの構成と配線、マイコンの候補と処理速度の推定値を示します。 | 全体を置き換える構成が見つからない場合があります。候補部品の拡充と速度推定の実測検証が課題です。 |

公開したCの例6件では、ECP5向けの合成とTR-1umへの変換を確認済みです。回路の生成だけでは電源投入時の動作や実機のタイミングまで保証できません。次の検証対象はDabao、FPGA、市販ICの端子波形と遅延です。
