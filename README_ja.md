# bio2rtl — Baochip Hackathon 2026

[English](README.md) · [提出版を取得](#get-files) · [環境の選び方](#environment) · [解析とRTL生成](#demo-bio2spec) · [Dabaoで試す](#dabao) · [FPGA・市販ICと比較](#demo-fpga) · [再生成](#rebuild) · [設定](#project-settings) · [検証結果](#results)

**bio2rtlは、BaochipのBIOで試作した機能を、どの半導体で実現するか検討するためのツールです。** 同じBIOプログラムから、市販ICやマイコンの候補を調べたり、FPGAやASIC向けの専用回路を生成したりできます。

BIOは、メインCPUから独立して端子の読み書きや演算を行う、Baochipのプログラマブルな入出力回路です。例えば、パルスを数え続け、指示を受けたときだけ表示を更新するカウンタをBIOで試作したとします。

| 知りたいこと | コマンド | カウンタの例で得られるもの |
|---|---|---|
| 市販ICで組めるか。どのマイコンで処理できるか | `bio2rtl spec`（bio2spec） | カウンタ、保持レジスタ、リセット信号を反転するICの計3個で組む案。候補のマイコンごとに必要な端子と処理速度の見積もり |
| FPGAにどんな回路を載せればよいか | `bio2rtl deploy` | CPUや命令メモリを含まない、合成可能なSystemVerilog（RTL） |
| 専用ICにするとどの程度の規模になるか | `bio2rtl build` | TR-1umの標準セル318個を使うコアの回路図とネットリスト |

部品選定機能の **bio2spec** は `bio2rtl spec` として使えます。候補のマイコンごとにプログラムを移植する前に、端子数や処理速度を比較できます。

## 逆アセンブルしたファイルだけで試す

**WSLのBash**　[CLIをインストール](docs/SETUP.md#install-cli)し、[counter.dis](examples/counter_capture_8bit/counter.dis) を空のフォルダにコピーします。このファイルには機械語と逆アセンブルした命令が入っています。そのフォルダで次のコマンドを実行します。どちらのコマンドも単独で使えます。

```bash
bio2rtl spec counter.dis
bio2rtl deploy counter.dis
```

- `build/counter/spec/report.html` をブラウザで開くと、機能図、部品候補、配線、採用条件を確認できます。
- `build/counter/deploy/core.sv` が専用回路のRTLです。入力を読み取るタイミングは外部から指定します。

両デモとも、この2つの操作にTOMLは不要です。CLIをインストールせずに[リポジトリから両デモを実行する](#demo-bio2spec)ことも、[同梱のレポートだけを読む](#reports)こともできます。

![カウンタの解析結果。GPIO1の立ち下がりで数え、GPIO2の立ち上がりでその値を保持し、8本の端子に出力する](examples/counter_capture_8bit/report/architecture.svg)

**図の読み方**　F1はパルスを数え、F2は表示用の値を保持します。GPIO1にパルスが入っても、GPIO2が立ち上がるまで表示は変わりません。GPIO3をHighにすると両方が0に戻ります。

## 2つのデモ

| デモ | 確認する動作 | 生成済みの資料 |
|---|---|---|
| [1．8ビットカウンタと表示の保持](#demo-1-counter-with-capture-register) | 6回数えて表示を更新する。さらに3回数えても、次の更新まで表示は6のまま | [機能ブロック図](examples/counter_capture_8bit/report/architecture.svg) · [IC配線表](examples/counter_capture_8bit/wiring.md) · [RTL](examples/counter_capture_8bit/fpga/core.sv) |
| [2．シリアル入力でLEDを調光する](#demo-2-serial-input-pulse-density-modulator) | 8ビットの設定値で、出力がHighになる割合を変える。パルス密度変調（PDM）を使う | [機能ブロック図](examples/serial_pdm_8bit/report/architecture.svg) · [IC配線表](examples/serial_pdm_8bit/wiring.md) · [RTL](examples/serial_pdm_8bit/fpga/core.sv) |

はじめて実機で試す場合は、数える操作と表示を更新する操作を目で追えるデモ1を推奨します。両デモとも、Dabao 1枚で試験信号の生成とBIOの実行を兼ねます。FPGAと市販ICは比較したい場合に追加します。

> **検証状況**　両デモともシミュレーションと回路生成まで確認済みです。Dabao、ULX3S、市販ICでの動作は未確認です。以下の表示と波形は実機試験の期待値です。[検証条件と結果](#results)

<a id="environment"></a>

## どの環境で作業するか

Windowsを使う場合は、目的に応じて次の環境を選びます。インストールと動作確認の手順は[環境構築ガイド](docs/SETUP.md)にあります。

| やりたいこと | 作業環境 | 次に開く手順 |
|---|---|---|
| 作成済みの機能図や部品候補を見る | Windowsのブラウザのみ | [同梱レポートを開く](#reports) |
| Dabaoで2つのデモを動かす | [WindowsのPowerShell](docs/SETUP.md#windows) | [デモ用アプリとBIOプログラムを書き込む](#dabao) |
| 同梱の `top.bit` をULX3Sに書き込む | WindowsのPowerShellと[openFPGALoader](docs/SETUP.md#programmer) | [FPGAと比較する](#demo-fpga) |
| `spec` で部品を調べる、`deploy` でRTLを作る | [通常のUbuntu WSL](docs/SETUP.md#ubuntu)とRust | [PCで両デモを解析する](#demo-bio2spec) |
| `bio2rtl build` で専用回路を作り、Xschemで `.sch` を開く | [ISHI会のOpenSUSI-TR10用WSL](docs/SETUP.md#ishi)を推奨 | [カウンタの回路図を生成して開く](docs/SETUP.md#pdk) |

**WSLは1つで十分です。** ISHI会の環境でも解析とRTL生成ができます。シミュレーションやFPGA合成を行う場合は[工程別のツール](docs/SETUP.md#tools)を追加します。`cargo build` はツール本体を、`bio2rtl build` はBIOプログラムから専用回路を作ります。

<a id="get-files"></a>

## ファイルを取得する

提出用ブランチは `submission/hackathon-2026` です。**レポートを読むだけなら**、[提出版のZIP](https://github.com/doraneko94/bio2rtl/archive/refs/heads/submission/hackathon-2026.zip)を展開し、[同梱レポートの開き方](#reports)に進みます。

**実機を試す場合はWindowsのPowerShell、解析や回路生成を行う場合はWSLのBash** で、次の2行を実行します。両方を使う場合は、Windowsの作業フォルダとWSLのホーム（`cd ~`）にそれぞれ取得します。

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

以降のコマンドは、各環境のリポジトリ直下で実行します。LinuxのPCでは、WSLの手順をそのままBashで実行できます。

すでに取得済みなら、`git branch --show-current` でブランチ名を確認します。提出用ブランチを更新するには、作業中の変更を保存してから `git pull --ff-only` を実行します。WindowsとWSLの両方を使う場合は、両方で `git rev-parse --short HEAD` の結果が一致することを確認してください。

## デモの試し方を選ぶ

[PCで解析する](#demo-bio2spec)ときは `.dis` を使います。基板は不要です。[Dabaoで動かす](#dabao)ときは `program.bin` を転送します。事前にPCで解析したり、RTLを生成したりする必要はありません。

| デモ | リポジトリ内のフォルダ | PCで解析するファイル | Dabaoに転送するファイル |
|---|---|---|---|
| カウンタ | [examples/counter_capture_8bit](examples/counter_capture_8bit/) | `counter.dis` | `program.bin`（160バイト） |
| 直列PDM | [examples/serial_pdm_8bit](examples/serial_pdm_8bit/) | `serial_pdm.dis` | `program.bin`（172バイト） |

各デモの名前付き `.dis` は、同じフォルダの `program.dis` とバイト単位で一致します。両方のデモで `program.dis` を使うと既定の出力先が `build/program/` に重なるため、以下では名前付きのファイルを使います。[再アセンブルした場合](#rebuild)は、新しく生成した `program.dis` と `program.bin` を使います。

<a id="reports"></a>

### 同梱レポートを開く

展開したフォルダの `examples` から、カウンタなら `counter_capture_8bit`、PDMなら `serial_pdm_8bit` を選び、`report/report.html` をブラウザで開きます。図やJSONも参照できるように、同じフォルダのファイルはまとめて置いてください。GitHub上ではHTMLのソースが表示されます。

ブラウザでの表示例は、[PDMの機能と入出力](docs/report-design/corrections/after/pdm-1366-functions.webp)、[MCUの比較](docs/report-design/corrections/after/pdm-1280-mcu.webp)、[カウンタのGPIO割り当て](docs/report-design/corrections/after/counter-1366-pins.webp)で確認できます。

<a id="demo-bio2spec"></a>

## PCで部品の候補を調べる

**WSLのBash（通常のUbuntuで可）**　[提出版を取得](#get-files)し、[Rust、Cargo、Cリンカ](docs/SETUP.md#rust)を用意します。リポジトリ直下で以下を実行します。部品データベースは実行ファイルに含まれるため、ビルドが済めばオフラインで解析できます。

**1．bio2rtlをビルドする**　以降は同じBashで作業します。

```bash
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
```

**2．レポートを生成する**　試したいデモの行を実行します。両方実行しても出力先は別々です。

```bash
"$BIO2RTL" spec examples/counter_capture_8bit/counter.dis
"$BIO2RTL" spec examples/serial_pdm_8bit/serial_pdm.dis
```

**3．Windowsのブラウザで開く**　WSLのBashで `(cd build && explorer.exe .)` を実行します。カウンタは `counter/spec/report.html`、PDMは `serial_pdm/spec/report.html` を開きます。同じフォルダに機能ブロック図（`architecture.svg`）と解析データ（`report.json`）があります。

> **再実行するとき**　`spec` と `deploy` は既存のファイルを上書きしません。出力先にファイルがある場合は、コマンドの末尾に `-o build/counter/spec-2` などを付け、新規または空のフォルダを指定します。

### レポートの読み方

まず **Summary** で機能とGPIOの入出力数を確認します。カウンタは入力3本・出力8本、PDMは入力5本・出力1本です。ICやマイコンの候補には動作条件があるため、次の順に確認します。

1. **Functional architecture** でF1などの機能番号を選び、表と図を照らし合わせます。カウンタではF1からF2へ値を渡す経路、PDMでは加算結果が次の加算に戻る経路を追います。
2. **Discrete IC solutions** の先頭にある全体構成を確認します。カウンタは3個、PDMは5個です。**Physical wiring diagram** を開くと端子番号を確認できます。部分構成は別の一覧にあります。
3. **Microcontroller solutions** の **Required sampling rate** は、両デモとも初期状態では空欄です。例としてPDMで `50` を入力し、単位に `kHz` を選ぶと、処理速度の推定上限を満たす候補はRP2040とRP2350Aです。型番を開き、**GPIO assignment** で入出力の割り当てを確認します。PicoのGP番号とICの物理端子番号は別の列です。
4. **Verification and limitations → Unresolved behavior** で、解析できなかった処理を確認します。未解析項目がなくても、実機での動作や電気的な条件は個別に検証する必要があります。

<a id="portable-rtl"></a>

### 同じ入力から汎用RTLを生成する

**WSLのBash**　上の手順1で設定した `$BIO2RTL` を使います。手順2の `spec` は省略できます。次のコマンドは、機械語から入力・出力に使うGPIOと回路の動作を読み取り、合成可能なSystemVerilogを生成します。

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/counter.dis
"$BIO2RTL" deploy examples/serial_pdm_8bit/serial_pdm.dis
```

| デモ | 生成されるRTL | 同梱のULX3S用回路との関係 |
|---|---|---|
| カウンタ | `build/counter/deploy/core.sv` | [同梱のコア](examples/counter_capture_8bit/fpga/core.sv)と同じです。[top.sv](examples/counter_capture_8bit/fpga/top.sv) が入力を同期し、25 MHzを1,250分周します。 |
| 直列PDM | `build/serial_pdm/deploy/core.sv` | [ULX3S用のtop.sv](examples/serial_pdm_8bit/fpga/top.sv) は同期と分周を内蔵したコアに接続します。[同梱のコア](examples/serial_pdm_8bit/fpga/core.sv)か、[手順2で時間条件を検証したコア](#rebuild)を使います。 |

どちらのコマンドも、外部から入力の読み取り時刻を指定する回路（`sample-equivalent`）を生成します。リセット解除後、`sample_enable` がHighのとき、`clk` の立ち上がりで同期済みの `sampled_gpio` を読み込み、前回の処理結果を `pad_data`（出力値）と `pad_oe`（出力許可）に反映します。読み取り間隔は固定されていません。

同じフォルダの `program.bin` は元のBIO機械語です。`report.json` にはGPIOの対応、設定値の出所、検証状況が記録されます。FPGAに書き込む `top.bit` は[同梱版を使う](#demo-fpga)か、[合成と配置配線を行って作成](#rebuild)します。

<a id="dabao"></a>

## Dabaoで動作を確かめる

**WindowsのPowerShell**　[Windows側のツールを準備](docs/SETUP.md#windows)して、Windows側のリポジトリを開きます。両デモとも同梱の `program.bin` を使うので、WSLもbio2rtlのビルドも不要です。

Dabao、データ通信対応のUSBケーブル、ジャンパ線、低電流LEDとLEDごとの2.2 kΩ抵抗を用意します。デモ1にはジャンパ3本とLED 8個、デモ2にはジャンパ5本とLED 1個を使います。LEDの代わりに高インピーダンスの測定器でも確認できます。

| 書き込むファイル | 役割 | 書き込み方法 |
|---|---|---|
| `apps.uf2` | DabaoのメインCPUが `test` コマンドを受け付け、試験信号を出す | デモ別にビルドして `BAOCHIP` ドライブへコピー |
| `program.bin` | BIOで試験信号を読み、LEDを駆動する | 同梱のバイナリを `bio-loader` でUSBシリアル経由で転送 |

**デモを切り替えるときは、電源を切って信号線をすべて外してから、両方のファイルを切り替えてください。** 例として27番ピンはデモ1では出力、デモ2では入力です。起動時には[ローダー](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs)が保存済みのBIOを復元します。

### 1．Windowsでデモ用コンソールをビルドして書き込む

1. 元のアプリを復元するためのUF2をPCに保存し、loaderとkernelの版、元のBIOバイナリ、ピン割り当て、Quantum周波数を控えます。手順中のソースのバックアップとは別に用意してください。
2. [Xousの説明](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md) で、現在のloaderとkernelが今回のアプリに対応していることを確認します。**[デモ1の手順](examples/counter_capture_8bit/dabao-console/README.md) または [デモ2の手順](examples/serial_pdm_8bit/dabao-console/README.md)** の「Windowsでビルドする」をPowerShellで実行します。デモごとに異なる2ファイルをXousの作業コピーに入れ、`cargo xtask dabao dabao-console` で `apps.uf2` を作ります。
3. 同じ手順の「書き込み、操作、復元」の1～2を実行します。PROGを押しながらUSB接続し、`BAOCHIP` にUF2をコピーします。転送後に安全に取り外し、PROGで再起動します。通常起動でUSBシリアルが現れたら、このページに戻ります。

<a id="bio-loader"></a>

### 2．Windowsでbio-loaderを準備してCOMポートを調べる

どちらのデモでも、[bio-loaderの修正版](https://github.com/doraneko94/bio-loader/tree/d8ab3c70cd82f07390c69fab6192cf5c5fc69a35)をPCにインストールします。pipxでのインストール後に起動できない不具合と、Dabaoから複数行の応答が一度に届くと一部が表示されない不具合を修正した版です。

DabaoのCOMポートを認識しているWindowsで、[Git、Python、pipx](docs/SETUP.md#windows)を用意します。PowerShellで**次のどちらか一方**を実行してください。

**新規インストール**

```powershell
pipx install "git+https://github.com/doraneko94/bio-loader.git@d8ab3c70cd82f07390c69fab6192cf5c5fc69a35"
bio-loader --help
```

**pipxでインストール済みのbio-loaderを更新する場合**

```powershell
pipx install --force "git+https://github.com/doraneko94/bio-loader.git@d8ab3c70cd82f07390c69fab6192cf5c5fc69a35"
bio-loader --help
```

`bio-loader --help` で使い方が表示され、オプションに `--port` と `--console` があれば、起動確認は完了です。

**WindowsのPowerShell**　他のシリアル端末を閉じます。接続前後の一覧を比べ、`COM7` をDabaoのポートに置き換えてください。

```powershell
[IO.Ports.SerialPort]::GetPortNames()
$Port = 'COM7'
```

以下の表では **[Dabaoの物理ピン番号](https://baochip.github.io/dabao/pinout/)** を使います。USBコネクタを上にして基板の表を見ます。LEDごとに出力ピンから2.2 kΩの抵抗を介してアノードへつなぎ、カソードをGND（33番）につなぎます。複数端子の合計許容電流は未確認です。負荷を抑える場合は測定器を使ってください。

デモを選び、**信号線を外したまま転送 → 電源を切って配線 → 再接続して操作**の順に進めます。50 kHzはBIOの入力読み取り周期を20 µsにする指定です。デモ2で使うTICKの目標周波数は別に設定されています。

[デモ1の転送と配線](#demo-1-counter-with-capture-register) · [デモ2の転送と配線](#demo-2-serial-input-pulse-density-modulator)

<a id="demo-1-counter-with-capture-register"></a>

## デモ1　8ビットカウンタと表示の保持

[プログラム](examples/counter_capture_8bit/program.S)はCOUNTの立ち下がりで1を加え、CAPTUREの立ち上がりでその時点の値を保存します。LEDが示すのは保存した値です。RESETがHighになると計数値と保存値の両方が0になります。

**転送（WindowsのPowerShell）**　[準備手順](#dabao)に沿ってカウンタ用のコンソールを書き込んでから実行します。

```powershell
bio-loader --port $Port --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

`bio clk 50000`、`Clock config accepted`、`Reload complete` が表示されたら、USBを抜きます。

**配線（電源オフ）**　同じDabao上の左列と右列を1行ずつジャンパでつなぎます。

| ホスト出力 | 信号 | BIO入力 |
|---|---|---|
| 35 (PB5) | COUNT | 29 (PB1) |
| 2 (PC12) | CAPTURE | 31 (PB2) |
| 27 (PB11) | RESET | 32 (PB3) |

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0（最下位） |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 出力ピン | 4 | 5 | 7 | 9 | 10 | 11 | 12 | 14 |

**WindowsのPowerShell**　USBをつなぎ直し、ポート番号が変わった場合は `$Port` を更新します。

```powershell
bio-loader --port $Port --console
```

**Dabaoのコンソール**　`Console ready` が表示されたら、同じ画面に `test` と入力します。使い方に `test counter` が含まれていることを確認し、下表のコマンドを1行ずつ入力します。

| コマンド | 内部の計数値 | LED表示（16進数） | 点灯するLED |
|---|---:|---|---|
| `test counter init` | — | 初期設定 | 判定しない |
| `test counter reset` | 0 | `00` | なし |
| `test counter count 6` | 6 | `00` | なし |
| `test counter capture` | 6 | `06` | D1、D2 |
| `test counter count 3` | 9 | `06` | D1、D2 |
| `test counter capture` | 9 | `09` | D0、D3 |
| `test counter reset` | 0 | `00` | なし |
| `test counter close` | — | ホスト端子を解放 | 判定終了 |

**確認の要点**　3回追加しても `06` を保ち、次の `capture` で初めて `09` に変わります。`Counter signal sequence complete` はホストが信号を出し終えたという応答です。LEDや測定器で出力を確認します。`Released` が出たらプロンプトでCtrl+Cを押します。

[配線の詳細](examples/counter_capture_8bit/README.md) · [FPGAとICで同じ操作を試す](#demo-fpga) · [機械語から作り直す](#rebuild)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

## デモ2　シリアル入力でLEDを調光する

[プログラム](examples/serial_pdm_8bit/program.S)は8ビットの設定値を上位ビットから順に受け取り、LATCHの立ち上がりで確定します。TICKが立ち上がるたびに、前回の計算で残った下位8ビットに設定値を加えます。和が256以上なら出力をHighにし、下位8ビットを次回に引き継ぎます。

**転送（WindowsのPowerShell）**　[準備手順](#dabao)に沿ってシリアルPDM用のコンソールを書き込んでから実行します。デモ1のジャンパとLEDはすべて外してください。

```powershell
bio-loader --port $Port --code examples/serial_pdm_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PB11,PB12,PC0'
```

`bio clk 50000`、`Clock config accepted`、`Reload complete` が表示されたら、USBを抜きます。

**配線（電源オフ）**　次の5本を同じDabao上でつなぎ、14番（PC0、PDM_OUT）に抵抗とLEDをつなぎます。

| ホスト出力 | 信号 | BIO入力 |
|---|---|---|
| 35 (PB5) | DATA | 29 (PB1) |
| 2 (PC12) | SHIFT_CLK | 31 (PB2) |
| 34 (PB4) | LATCH | 32 (PB3) |
| 5 (PC10) | RESET_n（Lowでリセット） | 27 (PB11) |
| 4 (PC11) | TICK | 26 (PB12) |

**WindowsのPowerShell**　USBをつなぎ直し、必要なら `$Port` を更新します。

```powershell
bio-loader --port $Port --console
```

**Dabaoのコンソール**　`Console ready` が表示されたら、同じ画面に `test` と入力します。使い方に `test serialpdm` が含まれていることを確認し、次のコマンドを順に入力します。設定値の転送とリセットを両方済ませると `start` が使えます。

```text
test serialpdm init
test serialpdm level 0
test serialpdm reset
test serialpdm start
```

`TICK enabled (1 kHz target)` と表示されたら、下表のコマンドを1行ずつ入力します。設定を変えるたびに数秒待ち、明るさの変化を確認します。

| コマンド | 256回のTICKのうち出力がHighになる回数 | TICKが等間隔の場合の点灯時間の割合 |
|---|---:|---:|
| `test serialpdm level 64` | 64 | 25% |
| `test serialpdm level 128` | 128 | 50% |
| `test serialpdm level 192` | 192 | 75% |
| `test serialpdm level 255` | 255 | 約99.61% |
| `test serialpdm level 0` | 0 | 0% |

**測定の要点**　4番のTICKと14番のPDM_OUTを同時に観測します。設定変更後、TICKが再開してから連続する256回の立ち上がりについて、出力が落ち着いた時点のHighを数えます。`128` ならHighとLowが交互に現れます。1 kHzは目標値です。設定値の転送中はTICKが一時停止し、OSの処理でも間隔が変わります。

**Dabaoのコンソールで終了する**　設定値を0にして少なくとも1回TICKが入ってから、以下を実行します。`stop` は直前の出力を保持します。点灯したままなら `close` の前に `test serialpdm reset` で消灯できます。リセット後も設定値は残ります。

```text
test serialpdm stop
test serialpdm close
```

`Host pads released` が出たらプロンプトでCtrl+Cを押します。[配線の詳細](examples/serial_pdm_8bit/README.md) · [回路の再生成](#rebuild)

<details>
<summary>コンソールのトラブル対処と元の構成への復元</summary>

| 症状 | 確認すること |
|---|---|
| COMポートが見つからない | `BAOCHIP` が表示されている間は書き込みモードです。通常起動後にポートを調べ直し、他の端末を閉じます。 |
| `test` の使い方だけが返る | `test` と入力して、`counter` と `serialpdm` のどちらが表示されるか確認します。デモが違う場合は[切り替え手順](#dabao)に戻ります。合っている場合はサブコマンドと引数を確認します。 |
| 操作後に応答が見えない | 操作済みの可能性があります。`count` を繰り返すと重複して数えるため、信号を確認してからリセットし、既知の状態から再試験します。 |
| `Host pads unavailable` | SD、QSPI、I²Cなどと共有する端子があります。ほかの利用者を確認し、競合が解消するまで試験を中断します。 |
| `Host pad release failed` | 同じデモの `close` を再実行します。解放に成功してから端末を終了します。 |

復元時は電源を切って試験配線を外します。[カウンタ](examples/counter_capture_8bit/dabao-console/README.md)／[PDM](examples/serial_pdm_8bit/dabao-console/README.md) の復元手順に従い、保存したUF2を書き戻し、元のBIOプログラムを元の端子設定・周波数で読み込みます。

</details>

<a id="demo-fpga"></a>

## FPGAや市販ICと比較する

**WindowsとDabao**　同梱のFPGA用ファイルや市販ICの配線表を使う場合は、WSLでの再生成は不要です。Dabaoのコンソールで同じ操作を繰り返し、各回路の出力を比べます。比較する回路は1種類ずつ追加できます。

電源を切って配線します。Dabaoのホスト出力をBIOと追加回路の入力に分岐し、GNDを共通にします。基板は個別に給電し、電源端子同士や出力同士は接続しません。未給電の回路に信号を入れないでください。

### ULX3S 85K

対象はECP5-85K搭載のv3.0.8／v3.1.8です。J1の角形パッドが1番です。両デモともDabaoの33番をJ1-4（GND）につなぎます。

| デモ | Dabaoのホスト出力 → ULX3Sの入力 | 観測する出力 |
|---|---|---|
| カウンタ | COUNT 35 → J1-6、CAPTURE 2 → J1-8、RESET 27 → J1-7 | LED0～7がD0～7に対応 |
| PDM | DATA 35 → J1-6、SHIFT_CLK 2 → J1-8、LATCH 34 → J1-7、RESET_n 5 → J1-10、TICK 4 → J1-9 | LED0がPDM_OUT |

**WindowsのPowerShell**　[Windows版openFPGALoader](docs/SETUP.md#programmer)を用意します。信号ジャンパを外したままFTDI側のUSBを接続し、`openFPGALoader -b ulx3s --detect` で対象を確認します。Windows側のリポジトリ直下で、選んだデモのコマンドだけを実行します。

カウンタ用の書き込みコマンドです。

```powershell
openFPGALoader -b ulx3s -m examples/counter_capture_8bit/fpga/top.bit
```

PDMを試す場合はこちらを使います。

```powershell
openFPGALoader -b ulx3s -m examples/serial_pdm_8bit/fpga/top.bit
```

`-m` は揮発性のSRAMに書き込みます。電源を切ると再書き込みが必要です。両基板に給電し、ホストが信号を出す前に用意したジャンパを閉じます。WindowsのPowerShellで `bio-loader --port $Port --console` を実行し、選んだデモの `init` からやり直し、オンボードLEDをDabao側の表示と比べます。

### 市販IC

市販ICへの書き込みは不要です。電源を切った状態で配線し、給電後に**Dabaoのコンソール**で各デモの操作を繰り返します。

| デモ | 配線表で使用する部品 | 信号の条件 |
|---|---|---|
| [カウンタの全端子](examples/counter_capture_8bit/wiring.md) | SN74HC393N、SN74HC273N、SN74HC04N 各1個 | COUNTの変化が上位桁まで伝わってからCAPTUREを入れる |
| [PDMの全端子](examples/serial_pdm_8bit/wiring.md) | TC74HC595AP(F)、SN74HC273N、TC74HC175AP(F) 各1個、CD74HC283E 2個 | 8ビットを転送してからLATCHを入れ、加算結果が落ち着いてからTICKを入れる |

各ICに3.3 Vを供給し、電源ピンとGNDの間に100 nFを1個ずつ置きます。入力の10 kΩ抵抗とLEDの接続は [カウンタの配線](examples/counter_capture_8bit/README.md) または [PDMの配線](examples/serial_pdm_8bit/README.md) に従います。PDMの配線表は標準候補のSN74HC595NとSN74HC175Nに対応する東芝製品を使っています。**NCは開放です。U5（TC74HC175AP）の10番は出力なのでGNDにつながないでください。**

BIOとFPGAは一定間隔で入力を読み、市販ICは端子の変化に直接反応します。カウンタでは異なる信号の変化を10 ms以上離します。BIOは同じサンプルでCOUNTとCAPTUREを検出すると加算後の値を保存しますが、市販ICで同時に入力した場合の結果は保証できません。

<a id="rebuild"></a>

## ソースから再現する

同梱ファイルで実機を試す場合は、この節を省略できます。ソースから作り直す場合は、[工程別の追加ツール](docs/SETUP.md#tools)を準備し、WSLのリポジトリ直下で作業します。

- **手順1だけ**なら、通常のUbuntu WSLでシミュレーションや再アセンブルができます。
- **手順2以降**は `bio2rtl build` を使うため、手順1からISHI会のWSLを推奨します。手順2の後は、FPGAなら手順3、Xschemなら手順4に進みます。回路図を開くだけなら手順3は不要です。

各手順で `$OUT` などの変数を引き継ぎます。**同じWSLのBashを開いたまま**進め、エラーが出たらその段階で止めます。

<details>
<summary>1．WSLで同梱の機械語を公式シミュレータにかける</summary>

**WSLのBash**　[PCで部品の候補を調べる](#demo-bio2spec)の「1．bio2rtlをビルドする」を済ませ、[シミュレーション用のツール](docs/SETUP.md#tools)を用意します。初回だけ [bio-sim](https://github.com/baochip/bio-sim) を取得してビルドします。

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

**再生成した機械語をDabaoで試す場合**　`cmp` で同梱版との一致を確認してから、WSLのBashで `(cd "$INPUT" && explorer.exe .)` を実行します。`program.bin` をWindows側のリポジトリ直下に `demo-program.bin` としてコピーします。**WindowsのPowerShell** で[デモ1](#demo-1-counter-with-capture-register)または[デモ2](#demo-2-serial-input-pulse-density-modulator)の転送コマンドの `--code` の引数だけを `.\demo-program.bin` に差し替えます。

</details>

<details>
<summary>2．WSLでIC配線を照合し、TR-1umの回路と時間条件を検証したRTLを生成する</summary>

**WSLのBash（ISHI会の環境を推奨）**　手順1の変数を使います。配線表の照合では `3 packages matched` または `5 packages matched` を確認します。

```bash
"$BIO2RTL" spec "$INPUT/$LISTING" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

[SATとABCが使えるYosys、Verilator、Make、C++コンパイラ](docs/SETUP.md#tools)を用意します。`bio2rtl build` がTR-1umの回路を生成します。次に、公式BIOのRTLを使って、命令の実行とGPIOの動作に関する検証データを作ります。`deploy` は[デモごとの時間設定](#project-settings)と検証データを照合し、入力を読み取る時刻と出力を更新する時刻を検証します。

```bash
cargo build --locked --release --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
export BIO2RTL_PROOF_YOSYS="$(realpath "$(command -v yosys)")"
"$BIO2RTL" build "$INPUT/$LISTING" -c "$D/project.toml" --build-dir "$OUT/mapped"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$OUT/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tests/timing/prepare_snapped.sh "$INPUT/$LISTING" "$OUT/mapped" "$Q" \
  "$BIO_SIM" "$OUT/projection" "$BIO2RTL" "$OUT/evidence"
"$BIO2RTL" deploy "$INPUT/$LISTING" -c "$D/project.toml" \
  --timing-evidence "$OUT/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$OUT/timed"
```

`$OUT/timed/core.sv` と `$OUT/timed/report.json` を確認します。`levels` の期待値は [検証結果](#results) にあります。`$OUT/mapped` には構造化Verilog、SPICE、Xschemの回路図が入ります。

</details>

<details>
<summary>3．WSLでULX3S用のビットストリームを作る</summary>

**手順2と同じWSLのBash**　手順2に加え、[nextpnr-ecp5とProject Trellisのecppack](docs/SETUP.md#tools)を使います。カウンタのボード用回路は入力の同期と分周を担当します。**カウンタの場合だけ**次の2行を実行し、この回路に接続するコアを作ります。

```bash
"$BIO2RTL" deploy "$INPUT/$LISTING" -o "$OUT/sample"
CORE="$OUT/sample/core.sv"
```

**PDMの場合**は手順2で同期と分周を含むコアを生成済みです。

```bash
CORE="$OUT/timed/core.sv"
```

以降は共通です。

```bash
mkdir -p "$OUT/fpga"
cp "$CORE" "$D/fpga/top.sv" "$D/fpga/pins.lpf" "$OUT/fpga/"
(cd "$OUT/fpga" && yosys -p 'read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json' > synthesis.log)
(cd "$OUT/fpga" && nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --json synth.json \
  --lpf pins.lpf --freq 25 --textcfg top.config --report route.json > route.log 2>&1)
(cd "$OUT/fpga" && ecppack --compress top.config top.bit)
sha256sum "$OUT/fpga/top.bit" "$D/fpga/top.bit"
```

`route.json` に使用資源と配置配線後の推定最高周波数が記録されます。使用したツールの版とハッシュを記録してください。

**生成したファイルを実機で試す場合**　WSLのBashで `(cd "$OUT/fpga" && explorer.exe .)` を実行します。開いたフォルダの `top.bit` をWindows側のリポジトリ直下に `demo-top.bit` という名前でコピーします。[ULX3Sの接続と検出](#demo-fpga)を済ませ、**WindowsのPowerShell** で同梱版の書き込みコマンドの代わりに次を実行します。

```powershell
openFPGALoader -b ulx3s -m .\demo-top.bit
```

</details>

<a id="demo-asic"></a>

<details>
<summary>4．ISHI会のWSLでTR-1umの回路図をXschemで開き、配線を照合する</summary>

**手順2と同じWSLのBash**　[XschemとTR-1umのPDK](docs/SETUP.md#pdk)を確認します。既存のPDKが使える場合は次の取得コマンドを省略します。PDKを新たに取得する場合は、以下を実行します。

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

**WSLのBashで続行**　Xschemが回路図から書き出すSPICEと、bio2rtlが生成したSPICEを比較し、回路図を開きます。

```bash
CORE_NAME="${LISTING%.dis}_core"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem -n -q -x -o "$PWD" --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
python3 tests/practical/xschem.py "$OUT/mapped/spice/$CORE_NAME.spice" "$OUT/mapped/xschem/$CORE_NAME.spice"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl "$CORE_NAME.sch")
```

`status` が `PASS` で、`checked_terminals` はカウンタが1,901、PDMが1,961です。これはセルの端子と配線の照合結果です。

</details>

<a id="results"></a>

## 検証結果と適用範囲

| 項目 | カウンタ | シリアル入力PDM |
|---|---:|---:|
| 機械語 / 入力数 → 出力数 | 160バイト / 3 → 8 | 172バイト / 5 → 1 |
| 公式シミュレータでDATA・OEが一致した観測点 | 574 / 574 | 286 / 286 |
| Dabaoで指定する入力の読み取り周期（50 kHz） | 20 µs | 20 µs |
| ULX3Sの入力サンプル間隔（25 MHzの分周数） | 50 µs（1,250） | 20.48 µs（512） |
| ULX3Sの組み合わせ論理 / フリップフロップ | 61 / 44 | 56 / 51 |
| TR-1umコアのセル数 / セル面積の合計 | 318 / 1,309,548.18 µm² | 333 / 1,318,280.88 µm² |
| 時間条件を指定した回路の証明 | [L1～L3 PASS、L4 UNKNOWN](examples/counter_capture_8bit/asic/time-proof.json) | [L1～L3 PASS、L4 UNKNOWN](examples/serial_pdm_8bit/asic/time-proof.json) |
| Dabao・ULX3S・市販ICの実機試験 | NOT_TESTED | NOT_TESTED |

**試験ごとに入力の読み取り周期が異なります。** [公式シミュレータの試験](docs/practical/preflight.md)では、Dabaoに指定する50 kHzでGPIOを直接読みます。表の時間等価性の証明では、25 MHzをデモごとに分周し、入力の同期、Quantum境界での入出力の確定、規定の再起動手順を前提にしています。

- **証明済み**　機械語からの回路生成（L1）、内部状態の更新（L2）、初期化後の外部動作（L3）。[設定なしで生成するコア](#portable-rtl)には、この時間条件の証明は含まれません。
- **未証明・未測定**　電源投入とプログラムのロードを含めた動作の一致（L4）は未証明です。短いパルスの取りこぼし、遅延、ジッタは実機で測定する必要があります。

PDMは256通りの設定で各256回、計65,536回の出力を[市販ICで組んだ回路のモデルと比較](docs/practical/listing-cli.md)しました。表のTR-1umの面積はコアのセルの合計で、入出力パッドと電源投入時のリセット回路は含みません。

<details>
<summary>ソフトウェアの自動試験と、回帰試験の「38/44」の内訳</summary>

[提出版の自動試験（d1f23ed）](https://github.com/doraneko94/bio2rtl/actions/runs/49100158754)は4ジョブすべてに合格しました。インストールしたCLIで両デモの `.dis` から設定なしでレポートとRTLを生成できることを確認しました。既存の5回路では、コア単体と周辺回路を含めた構成の計10条件で、TR-1umのセル数と面積が基準値と一致しました。

今回の2デモとは別に、[回帰試験用の44本のBIOプログラム](docs/semiconductor-selection/verification.json)すべてでレポートを生成しました。そのうち **38本** で、初期化後に同じ入力サンプル列を与えたとき、機械語から求めた状態の更新と端子出力が、再構成した回路と一致することを証明しました。

- 37件は回路全体を一括で証明しました。大規模フィルタ1件は一括では時間切れとなり、[分割して証明](docs/research-questions/functional-mapping/reconstruction/README.md)しました。
- 4分周器とI²C GPIOエキスパンダの2件は、所定のイベントが成立したときの状態遷移を別に証明しました。
- 4件は元の機械語に意図しないQuantum待機があり、一定周期での更新を証明できませんでした。[修正後の機械語](docs/semiconductor-selection/repaired/README.md)は各512サンプルの照合に合格しました。この結果は38件に含めていません。

</details>

[デモ用UF2の照合値と転送前の試験](docs/practical/preflight.md) · [両デモのRTLと再現手順](docs/practical/listing-cli.md) · [レポートの検証記録](docs/report-design/corrections/README.md) · [31本のBIOプログラムの検証結果](docs/qualification/README.md)

<a id="project-settings"></a>

## 自分のBIOプログラムを使う

**WSLのBash**　[CLIをインストール](docs/SETUP.md#install-cli)し、リンク後の機械語と命令を含む `.dis` を用意します。例えば `sensor.dis` なら、`bio2rtl spec sensor.dis` を実行し、`build/sensor/spec/report.html` を開きます。**Verification and limitations → Unresolved behavior** で、解析できなかった処理を確認します。

### 設定ファイルが必要になるとき

- **機能を調べる、汎用RTLを作る**　`spec` は `.dis` だけで実行できます。BIOが一定の周期（Quantum）でGPIOを読み、1周期ごとの処理を抽出できる場合は、`bio2rtl deploy sensor.dis` で汎用RTLも生成できます。GPIO番号と入出力方向は機械語から取得します。信号名は既定で `GPIO1` などになり、[設定ファイル](docs/TOML.md)の `[pins]` で一部だけ変更できます。
- **時間条件を指定する**　基準クロックと分周数はホスト側で決まります。`check` で設定を確認し、`build` でTR-1umに変換します。時間等価性を検証する `deploy` には、設定に加えて [`--timing-evidence` で渡す検証データ](#rebuild)が必要です。
- **外部信号をクロックに使う、特殊な入出力セルを選ぶ**　[詳細形式のTOML](docs/TOML.md)で実際の接続と動作条件を指定します。

[カウンタの設定ファイル](examples/counter_capture_8bit/project.toml)には、次の3項目だけを指定しています。

```toml
mode = "timing-equivalent"
clock_hz = 25000000
divider = 1250
```

`timing-equivalent` を選ぶと、入力を読み取る時刻と出力を更新する時刻まで検証します。基準クロック `clock_hz` を `divider` で割ると、入力を読み取る周波数になります。カウンタは25 MHz ÷ 1,250で20 kHz（50 µsごと）、[直列PDM](examples/serial_pdm_8bit/project.toml) は25 MHz ÷ 512で約48.83 kHz（20.48 µsごと）です。

`project.toml` を使うときは `-c project.toml` を付けます。省略すると、入力ファイルと同じフォルダ、次に作業フォルダの順で `bio2rtl.toml` を探します。デモに同梱した `project.toml` は自動適用されません。

[コマンド一覧](docs/CLI.md) · [部品選定の仕組み](docs/BIO2SPEC_ALLOCATION.md) · [マイコンへの割り当て例](docs/BIO2SPEC_PRODUCTION.md) · [時間条件の検証](docs/io-timing/README.md) · [旧提出版の4分周器とI²Cの手順](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README_ja.md#demo-fpga) · [Apache-2.0](LICENSE)
