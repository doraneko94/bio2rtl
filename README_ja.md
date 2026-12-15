# bio2rtl — Baochip Hackathon 2026

[English](README.md)

**bio2rtlは、BaochipのBIOで動かしたプログラムを、FPGA用のSystemVerilogやTR-1umの標準セル回路に変換します。** BIOはメインCPUとは独立して端子を読み書きするプログラマブルな入出力回路です。部品選定機能の **bio2spec**（`bio2rtl spec`）は、同じ機械語から回路の機能と必要な端子を調べ、市販ICの組み合わせやマイコンの候補を示します。

## デモ　8ビットカウンタの値をLEDに表示する

パルスを数え、**CAPTUREを受けたときだけ**表示を更新する回路を作ります。6回数えて表示し、さらに3回数えても表示は6のままです。次のCAPTUREで9に変わります。DabaoのBIO、FPGA、市販ICの順に、この動作を確かめます。後半に直列入力型PDMのファイルも示します。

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

`test close` の応答 **`Released`** を確認してから、同じTera Termで次を実行します。

```text
bio clear
```

**`CLEAR`** を確認します。これでBIOは停止し、保存済みプログラムの起動設定も消去されます。エラーなら先に失敗したコマンドを再実行してください。Tera Termを切断し、DabaoのUSBを抜きます。

<a id="demo-fpga"></a>

## 3. SystemVerilogを生成し、FPGAで動作を確かめる

ULX3S（ECP5-85K、v3.0.8またはv3.1.8）を使います。合成と配置配線はWSLで行い、FPGAへの書き込みはWindowsで行います。

### 通常のWSLでSystemVerilogを生成する

手順1で `bio2rtl` をインストールしたWSLのBashを使います。すでにプロンプトに `(OSS CAD Suite)` と表示されている場合は、同じWSLを新しいタブで開いてください。

```bash
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
cd ~/bio-sim/sw/counter
bio2rtl deploy counter.dis --firmware counter.bin
```

`deploy` はDabaoに転送した `counter.bin` と `counter.dis` を照合し、`build/counter/deploy/core.sv` を生成します。

### OSS CAD SuiteのLinux版をダウンロードして展開する

初回だけ、**WSLのBash** で次を実行します。Linux x64版をホームディレクトリに保存し、`~/oss-cad-suite` に展開します。

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

### ULX3S用に合成・配置配線する

生成した `core.sv` に、基板のクロックやLEDを接続する `top.sv` と端子を指定する `pins.lpf` を加えます。**同じBashで、最初の `(` から最後の `)` までまとめて実行します。** この括弧の中だけでOSS CAD Suiteのツールを使います。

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

成功すると、Windows側に `C:\bio-demo\counter.bit` ができます。WSLは元の環境に戻り、手順4の `bio2rtl spec` もそのまま実行できます。 [C版の生成・検証結果](examples/counter_capture_8bit/verification.json) · [外付けLED用のC版ビットストリーム](examples/counter_capture_8bit/fpga/from-c/counter.bit)

### ULX3Sに書き込む

初回だけ、**WindowsのPowerShell** でOSS CAD SuiteのWindows x64版を `C:\bio-demo` にダウンロードし、`C:\Tools` に展開します。

```powershell
cd C:\bio-demo
curl.exe -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-windows-x64-20261214.tgz
New-Item -ItemType Directory -Path C:\Tools -Force
tar.exe -xzf .\oss-cad-suite-windows-x64-20261214.tgz -C C:\Tools
```

**DabaoとULX3Sの電源を両方切ります。** PB5–PB1、PC12–PB2、PB11–PB3のジャンパ線を外します。8個のLEDと各2.2 kΩ抵抗はそのまま使い、抵抗の入力側の8本だけを表のとおり移します。カソードはGNDのままです。

| LED | 手順2のDabao出力 | 手順3のULX3S出力 | FPGA端子 |
|---|---|---|---|
| D0 | PC0 | J1-11 GN3 | C10 |
| D1 | PC1 | J1-12 GP3 | B9 |
| D2 | PC2 | J1-13 GN4 | A8 |
| D3 | PC3 | J1-14 GP4 | A7 |
| D4 | PC7 | J1-15 GN5 | B8 |
| D5 | PC8 | J1-16 GP5 | C8 |
| D6 | PC10 | J1-17 GN6 | C7 |
| D7 | PC11 | J1-18 GP6 | C6 |

角パッドがJ1の1番です。基板上のJ1パッド番号とGN/GP信号名を基準にしてください。公式回路図では直立オスヘッダーの番号で数えると奇数と偶数が入れ替わります。Bank 0が3.3 V設定（RV3接続、RV2開放）であることを確認します。LEDのGND、ULX3SのJ1-4（GND）、DabaoのGNDを共通にします。両基板の電源プラス側や出力同士をつながず、試験信号3本は両基板への給電が済むまで外しておきます。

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

書き込みが完了したら `exit` でPowerShellに戻ります。

ULX3SはSRAMに書き込んだ状態で給電を続けます。DabaoをUSBで起動し、両基板に給電してから試験信号を表の右列だけにつなぎます。

| 信号・Dabao CPU出力 | 手順2の接続先（外す） | 手順3の接続先 |
|---|---|---|
| COUNT · PB5 | PB1 | J1-6 GP0 / B11 |
| CAPTURE · PC12 | PB2 | J1-8 GP1 / A10 |
| RESET · PB11 | PB3 | J1-7 GN1 / A11 |

<a id="compare"></a>

### FPGAで同じ外付けLEDを動かす

Tera TermでDabaoのCOMポートに再接続し、以下を1行ずつ実行します。BIOは停止したままです。この手順では機械語の再転送や `bio reload` は行いません。メインCPUが試験信号を出し、FPGAが計数・保持・LED駆動を担当します。

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

外付けLEDの期待値は **`00 → 00 → 06 → 06 → 09 → 00`** です。手順2のBIOは50 kHz、FPGAは25 MHzを1,250分周した20 kHzで入力を取得します。低速操作後に整定した表示の比較であり、両者の実時間での一致は保証しません。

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

`report.html` をブラウザで開きます。機能図の **F1** はCOUNTの立ち下がりを数える8ビットカウンタ、**F2** はCAPTUREの立ち上がりで値を取り込む8ビットレジスタです。**Discrete IC solutions** で回路全体を実現する3個の構成を選び、**Physical wiring diagram** を開くと接続先をピン番号で確認できます。

### Dabaoにカウンタを戻す

ULX3Sを切り離したまま、DabaoだけをUSBに接続します。Tera Termを切断した状態で、PowerShellから手順1で生成した機械語を再転送します。UF2の再書き込みは不要です。

```powershell
cd C:\bio-demo
bio-loader --port COM7 --code .\counter.bin --quantum 50KHz --pads PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11
```

`Reload complete` を確認してDabaoの電源を切ります。手順2のジャンパ線3本（PB5–PB1、PC12–PB2、PB11–PB3）と、表のD0～D7の配線をDabaoに戻します。

### 電源と制御信号を配線する

電源を切り、ブレッドボードに次のDIP品を置きます。ICには3.3 Vを供給し、GNDをDabaoと共通にします。**各ICの電源ピンとGNDピンの間に、100 nFのセラミックコンデンサを1個ずつ**、ICのすぐ近くに置きます。

| 部品 | 役割 | 3.3 V | GND |
|---|---|---:|---:|
| U1 SN74HC393N | 4ビットカウンタ2段で8ビットを数える | 14 | 7 |
| U2 SN74HC273N | 表示する値を保持する | 20 | 10 |
| U3 SN74HC04N | RESETの極性を反転する | 14 | 7 |

Dabaoのジャンパ線はそのままで、CPU出力を次の各入力にもつなぎます。`U1.1` はU1の1番ピンです。各信号線から表の電源またはGNDに10 kΩの抵抗を1本ずつつなぎます。

| 信号 | CPU出力 | ICの入力 | 10 kΩの接続先 |
|---|---|---|---|
| COUNT | PB5 | U1.1 | 3.3 V |
| CAPTURE | PC12 | U2.11 | GND |
| RESET | PB11 | U1.2、U1.12、U3.1 | GND |

- U1.6をU1.13にもつなぎ、下位4ビットの桁上がりを上位段に伝えます。
- U3.2をU2.1につなぎます。U3の未使用入力（3、5、9、11、13）はGNDにつなぎ、未使用出力（4、6、8、10、12）は開放します。

### カウンタと表示用レジスタをつなぐ

各行のU1出力とU2入力を直結します。U2出力にはDabaoとは別の低電流LEDを8個使います。各出力から2.2 kΩの抵抗を1本ずつ経由してLEDのアノードにつなぎ、カソードをGNDにつなぎます。

| LED | U1出力 | U2入力 | LEDにつなぐU2出力 |
|---|---:|---:|---:|
| D0 | 3 | 3 | 2 |
| D1 | 4 | 4 | 5 |
| D2 | 5 | 7 | 6 |
| D3 | 6 | 8 | 9 |
| D4 | 11 | 13 | 12 |
| D5 | 10 | 14 | 15 |
| D6 | 9 | 17 | 16 |
| D7 | 8 | 18 | 19 |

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

**ISHI会のWSLのBash** で、同じ `counter.dis` から標準セル回路を作ります。25 MHzを500分周し、Dabaoと同じ50 kHzで入力を読む条件を指定します。`sample-equivalent` は、同じ入力列を与えたときの動作を比較するモードです。

```bash
cd ~/bio-sim/sw/counter
cat > sample.toml <<'EOF'
mode = "sample-equivalent"
clock_hz = 25000000
divider = 500
EOF
bio2rtl build counter.dis -c sample.toml --build-dir build/counter/tr1um
```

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

設定値に応じてパルスの密度を変え、LEDを調光する回路も同様に試せます。ファイルは [examples/serial_pdm_8bit/](examples/serial_pdm_8bit/) にあります。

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

クロックや分周数を指定する場合は、手順5の例を基に `project.toml` を作ります。設定の検査とTR-1um回路の生成は次のとおりです。

```bash
bio2rtl check my_bio.dis -c project.toml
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
