# bio2rtl — Baochip Hackathon 2026

[English](README.md) · [提出版を取得](#get-files) · [環境の選び方](#environment) · [PCで部品の候補を調べる](#demo-bio2spec) · [Dabaoで動作を確かめる](#dabao) · [FPGA・市販ICで比較する](#demo-fpga) · [回路を再生成する](#rebuild)

**bio2rtlは、BaochipのBIOプログラムからFPGAやASIC向けの専用回路を生成します。** 付属のbio2specを使うと、同じ機能を市販ICやマイコンで実現する場合に必要な部品、端子、処理速度も調べられます。

WSLで[CLIをインストール](docs/SETUP.md#install-cli)し、機械語を含む `counter.dis` のあるディレクトリで実行します。

```bash
bio2rtl spec counter.dis
bio2rtl deploy counter.dis
```

部品選定結果は `build/counter/spec/report.html`、汎用RTLは `build/counter/deploy/core.sv` に生成されます。対応するQuantumループでは外部の `sample_enable` が取得時刻を決めます。時間等価性を要求する場合は[クロックと分周数](docs/TOML.md)を明示し、独立した証跡を渡します。

BaochipのBIOは、メインCPUから独立してピンの読み書きや演算を行うプログラマブルな入出力回路です。例えば「パルスを数え続け、指示が来た時点の値だけを表示する」という処理をBIOで試作したとします。試作後は、同じ機械語を含む逆アセンブル結果（`.dis`）から、次の選択肢を比較できます。

| 検討したいこと | 使うコマンド | カウンタの例で得られるもの |
|---|---|---|
| 市販ICをいくつ使うか。別のマイコンで処理できるか | `bio2rtl spec`（bio2spec） | カウンタ、保持レジスタ、リセット極性を反転するICの3個で組む案。マイコンの端子数や処理時間の条件 |
| FPGAに移すとどんな回路になるか | `bio2rtl deploy` | CPUや命令メモリを含まない、合成可能なSystemVerilog |
| 専用ICにするとどの程度の規模になるか | `bio2rtl build` | TR-1umの標準セル318個を使うコアの回路図と接続情報 |

BIOで動作を決めておけば、候補のマイコンごとにプログラムを書き直す前に、必要な端子数や処理速度を比較できます。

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

Windows PCで試す場合は、次の3つから目的に合う環境を選びます。[環境構築ガイド](docs/SETUP.md)には、インストール方法と動作確認のコマンドがあります。

- **Windowsだけで試せること**　同梱のレポートはブラウザで読めます。[Dabaoのデモ](#dabao)では、[PowerShellで準備](docs/SETUP.md#windows)し、デモ用アプリのビルド、書き込み、BIOの転送を行います。同梱の `top.bit` を使った[ULX3Sとの比較](#demo-fpga)にもWSLは不要です。
- **通常のUbuntu WSLでできること**　[UbuntuとRustを準備](docs/SETUP.md#ubuntu)すれば、Bashで `bio2rtl spec` による部品選定、`check` による設定の確認、`deploy` によるRTL生成ができます。シミュレーションやFPGA合成も[必要なツール](docs/SETUP.md#tools)を追加すれば行えます。
- **`bio2rtl build` を使うなら、ISHI会のWSLを推奨**　[OpenSUSI-TR10用のイメージ](docs/SETUP.md#ishi)を使うと、生成した専用回路の回路図（`.sch`）を同じ環境のXschemで開けます。部品選定やRTL生成もここで行えるため、別途Ubuntuを用意する必要はありません。[カウンタの回路図を生成して開く](docs/SETUP.md#pdk)

**`cargo build` はbio2rtl本体を作るコマンドです。** `bio2rtl build` はBIOプログラムから専用回路を作るコマンドです。前者のためだけにISHI会のWSLを導入する必要はありません。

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

どちらのデモにも、同じBIOプログラムの解析用ファイルと実行用ファイルが入っています。**PCでの解析とDabaoでの動作確認は、それぞれ単独で試せます。** 両方試す場合も順序は自由です。

| 比較項目 | [PCで部品の候補を調べる](#demo-bio2spec) | [Dabaoで動作を確かめる](#dabao) |
|---|---|---|
| 実行環境 | WSLのBash（通常のUbuntuで可） | WindowsのPowerShell → Dabaoのコンソール |
| 目的 | 同じ機能を実現する市販ICやマイコンの候補を探す | 元のBIOプログラムを動かして出力を確認する |
| 使うファイル | `counter.dis` または `serial_pdm.dis`（逆アセンブル結果） | `program.bin`（実行用の機械語） |
| 手順 | PCでbio2rtlをビルドし、`bio2rtl spec` でレポートを作る | デモ用コンソールをビルドしてDabaoに書き込む。`bio-loader` でBIOプログラムを転送し、電源を切って配線する |
| 省略できる作業 | 基板の用意と配線 | bio2rtlのビルドと解析、FPGA用の回路生成 |
| デモ1の例 | レポートで、カウンタと表示の保持に使うIC 3個の型番と接続を調べる | LEDに6を表示してからさらに3回数え、次の `capture` で初めて表示が9に変わるかを確かめる |

名前付きの各ファイルは、同じデモディレクトリにある従来の `program.dis` とバイト単位で同一です。[再アセンブルの手順](#rebuild)では、新たに生成した `program.dis` と `program.bin` を使います。

<a id="reports"></a>

### 同梱レポートを開く

展開したフォルダの `examples` から、カウンタなら `counter_capture_8bit`、PDMなら `serial_pdm_8bit` を選び、`report/report.html` をブラウザで開きます。図やJSONも参照できるように、同じフォルダのファイルはまとめて置いてください。GitHub上ではHTMLのソースが表示されます。

ブラウザでの表示例は、[PDMの機能と入出力](docs/report-design/corrections/after/pdm-1366-functions.webp)、[MCUの比較](docs/report-design/corrections/after/pdm-1280-mcu.webp)、[カウンタのGPIO割り当て](docs/report-design/corrections/after/counter-1366-pins.webp)で確認できます。

<a id="demo-bio2spec"></a>

## PCで部品の候補を調べる

**WSLのBash（通常のUbuntuで可）**　[安定版Rust、Cargo、Cリンカ](docs/SETUP.md#rust)を準備します。最初の2行でツールをビルドし、実行ファイルの場所を変数に設定します。続く2行でカウンタとPDMを解析します。部品データベースは実行ファイルに含まれるため、ビルド後の解析はオフラインで行えます。

```bash
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
"$BIO2RTL" spec examples/counter_capture_8bit/counter.dis
"$BIO2RTL" spec examples/serial_pdm_8bit/serial_pdm.dis
```

**Windowsのブラウザ**　WSLのBashで `(cd build && explorer.exe .)` を実行し、エクスプローラーで `counter/spec` と `serial_pdm/spec` の各フォルダにある `report.html` を開きます。`architecture.svg` は機能ブロック図、`report.json` は他のツールで使える解析結果です。

### レポートで確認すること

1. **Functional architecture** でF1などの機能番号を選び、表と図を照らし合わせます。カウンタではF1からF2へ値を渡す経路、PDMでは加算結果が次の加算に戻る経路を追います。
2. **Discrete IC solutions** の先頭にある全体構成を確認します。カウンタは3個、PDMは5個です。**Physical wiring diagram** を開くと端子番号を確認できます。部分構成は別の一覧にあります。
3. **Microcontroller solutions** の **Required sampling rate** は、両デモとも初期状態では空欄です。例としてPDMで `50` を入力し、単位に `kHz` を選ぶと、処理速度の推定上限を満たす候補はRP2040とRP2350Aです。型番を開き、**GPIO assignment** で入出力の割り当てを確認します。PicoのGP番号とICの物理端子番号は別の列です。
4. **Verification and limitations → Unresolved behavior** で、解析できなかった処理を確認します。未解析項目がなくても、実機での動作や電気的な条件は個別に検証する必要があります。

### 同じ入力からFPGA用の回路を作る（任意）

**WSLのBash（前の手順と同じ端末）**　`$BIO2RTL` を使って`counter.dis` または `serial_pdm.dis` からFPGA用のRTLを生成します。RTLは、入力に応じて回路がいつ、どの値を記憶し、出力するかを記述したものです。新規または空の出力先を指定します。

```bash
"$BIO2RTL" deploy examples/counter_capture_8bit/counter.dis
"$BIO2RTL" deploy examples/serial_pdm_8bit/serial_pdm.dis
```

`build/counter/deploy/core.sv` にカウンタと保持レジスタの回路が生成されます。ULX3Sでは [ボード側の回路](examples/counter_capture_8bit/fpga/top.sv) が入力の同期とクロックの分周を担い、[ピン制約](examples/counter_capture_8bit/fpga/pins.lpf) が信号と物理端子を対応付けます。[同梱のRTL](examples/counter_capture_8bit/fpga/core.sv) と比較できます。

直列PDMのコマンドは外部の有効信号で進むサンプル等価コアを生成します。ULX3S用のPDMラッパーには[時間検証の手順](#rebuild)で生成した時間等価コアを使います。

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

信号線を外したまま、選んだデモの「転送」を実行します。`bio clk 50000`、`Clock config accepted`、`Reload complete` を確認してからUSBを抜き、配線します。50 kHzはBIOが入力を読み取る周期を20 µsにするための指定です。PDMの試験信号の周波数とは異なります。

**表の番号は[Dabaoの物理ピン番号](https://baochip.github.io/dabao/pinout/)です。** USBコネクタを上にして基板の表を見ます。LEDは出力ごとに「出力ピン → 2.2 kΩ → LEDのアノード、カソード → GND（33番）」とつなぎます。複数端子の合計許容電流は未確認です。負荷を抑える場合は測定器を使ってください。

準備ができたら、[デモ1の転送と配線](#demo-1-counter-with-capture-register) または [デモ2の転送と配線](#demo-2-serial-input-pulse-density-modulator) に進みます。

<a id="demo-1-counter-with-capture-register"></a>

## デモ1　8ビットカウンタと表示の保持

[プログラム](examples/counter_capture_8bit/program.S)はCOUNTの立ち下がりで1を加え、CAPTUREの立ち上がりでその時点の値を保存します。LEDが示すのは保存した値です。RESETがHighになると計数値と保存値の両方が0になります。

**転送（WindowsのPowerShell）**　[準備手順](#dabao)に沿ってカウンタ用のコンソールを書き込んでから実行します。

```powershell
bio-loader --port $Port --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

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

**Dabaoのコンソール**　`Console ready` が表示されたら、同じ画面で下表の `test` コマンドを1行ずつ入力します。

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

**Dabaoのコンソール**　`Console ready` が表示されたら、同じ画面で次の4行を順に入力します。設定値の転送とリセットの両方を済ませるまで `start` は受け付けられません。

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
| `test` の使い方だけが返る | 各UF2が受け付けるのは片方のデモだけです。デモ名、空白、書き込んだUF2を確認します。 |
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

**WSLのBash**　[部品選定の手順](#demo-bio2spec)の冒頭2行を実行し、[シミュレーション用のツール](docs/SETUP.md#tools)を用意します。初回だけ [bio-sim](https://github.com/baochip/bio-sim) を取得してビルドします。

```bash
git clone https://github.com/baochip/bio-sim.git build/practical-bio-sim
git -C build/practical-bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C build/practical-bio-sim build
```

カウンタを試す場合は、次の3行で入力と分周数を指定します。

```bash
NAME=counter_capture_8bit
LISTING=counter.dis
VECTORS=sequence.csv
Q=1250
```

PDMを試す場合は、以下の3行を使います。

```bash
NAME=serial_pdm_8bit
LISTING=serial_pdm.dis
VECTORS=vectors.json
Q=512
```

以下は共通です。`OUT` は実行ごとに新しく作ります。`Q` は後の回路生成で使う分周数です。ここでのシミュレーションでは両方とも25 MHzを500分周します。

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

`settled DATA/OE observations matched` の直前の件数を確認します。カウンタは574件、PDMは286件です。出力値（DATA）と出力の有効・無効（OE）を照合しています。ログは `$OUT/apb/official.log` にあります。

**WSLでアセンブリから作り直す場合**は、RV32I対応のGNU binutils（Ubuntuの `binutils-riscv64-linux-gnu`）を追加し、次を実行します。

```bash
INPUT="$OUT/assembly"
LISTING=program.dis
python3 examples/assemble_bio.py "$D/program.S" "$BIO_SIM" "$INPUT"
cmp "$D/program.bin" "$INPUT/program.bin"
```

未変更のデモなら `linked_errors` は空で、`cmp` は何も表示せず終了します。上の `check` と `simulate_demo.py` を再実行すると、新しい `program.dis` と `program.bin` を使えます。プログラムを変更した場合は、期待値と端子割り当ても再確認します。

**再生成した機械語をDabaoで試す場合**　`cmp` で同梱版との一致を確認してから、WSLのBashで `(cd "$INPUT" && explorer.exe .)` を実行します。`program.bin` をWindows側のリポジトリ直下に `demo-program.bin` としてコピーします。**WindowsのPowerShell** で[デモ1](#demo-1-counter-with-capture-register)または[デモ2](#demo-2-serial-input-pulse-density-modulator)の転送コマンドの `--code` の引数だけを `.\demo-program.bin` に差し替えます。

</details>

<details>
<summary>2．WSLでIC配線を照合し、TR-1umの回路と時間条件を検証したRTLを生成する</summary>

**WSLのBash（ISHI会の環境を推奨）**　手順1の変数を使います。配線表の照合では `3 packages matched` または `5 packages matched` を確認します。

```bash
"$BIO2RTL" spec "$INPUT/$LISTING" -o "$OUT/spec"
python3 examples/performance/wiring.py "$OUT/spec/report.json" "$D/wiring.md" --check
```

[SATとABCを使えるYosys、Verilator、Make、C++コンパイラ](docs/SETUP.md#tools)を用意します。`bio2rtl build` はTR-1umの回路を生成します。次の検証ツールが公式BIOの動作と照合するためのデータを作り、`deploy` がそのデータを使って入力を読む時刻と出力を更新する時刻を検査します。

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
| 公式シミュレータでのDATA・OE照合 | 574点 | 286点 |
| Dabaoで指定する入力の読み取り周期（50 kHz） | 20 µs | 20 µs |
| ULX3Sの入力サンプル間隔（25 MHzの分周数） | 50 µs（1,250） | 20.48 µs（512） |
| ULX3Sの組み合わせ論理 / フリップフロップ | 61 / 44 | 56 / 51 |
| TR-1umコアのセル数 / セル面積の合計 | 318 / 1,309,548.18 µm² | 333 / 1,318,280.88 µm² |
| 時間条件を指定した回路の証明 | [L1～L3 PASS、L4 UNKNOWN](examples/counter_capture_8bit/asic/time-proof.json) | [L1～L3 PASS、L4 UNKNOWN](examples/serial_pdm_8bit/asic/time-proof.json) |
| Dabao・ULX3S・市販ICの実機試験 | NOT_TESTED | NOT_TESTED |

ULX3Sのカウンタはボード側の回路で入力を同期・分周し、PDMは生成したコア内で同期・分周します。表の証明は両デモの時間条件を指定した回路が対象です。Dabaoの50 kHz設定での動作は、[公式シミュレータで別に照合](docs/practical/preflight.md)しています。

L1は機械語からの回路生成、L2は内部状態の更新、L3は初期化後の外部動作を対象とします。証明の前提は25 MHz、表の分周数、入力同期、Quantum境界での入出力の確定、規定の起動手順です。電源投入からロードを含む全体の一致（L4）は未証明です。セル面積には入出力パッドや電源投入時のリセット回路を含みません。

PDMは全256設定で各256回、合計65,536回の出力も照合済みです。短いパルスの取りこぼし、実機の遅延、ジッタは実測が必要です。

[デモ用UF2の照合値と転送前の試験](docs/practical/preflight.md) · [レポートと回路生成の検証記録](docs/report-design/corrections/README.md) · [31本のBIOプログラムの検証結果](docs/qualification/README.md)

## 自分のBIOプログラムを使う

**WSLのBash**　[CLIをインストール](docs/SETUP.md#install-cli)しておくと、自分の作業フォルダから `bio2rtl` を呼び出せます。`spec`、`check`、通常の `deploy` はUbuntu WSLで実行できます。`bio2rtl build` を使う場合は、[ISHI会のWSL](docs/SETUP.md#ishi)を推奨します。

自作のBIOプログラムを逆アセンブルし、機械語と命令が並ぶ `.dis` ファイルを `spec` に渡します。回路を生成する場合は [プロジェクト設定](docs/TOML.md) でGPIO、クロック、比較する動作の範囲を指定します。未解析の処理はレポートの **Verification and limitations → Unresolved behavior** で確認できます。

[コマンド一覧](docs/CLI.md) · [部品選定の仕組み](docs/BIO2SPEC_ALLOCATION.md) · [マイコンへの割り当て例](docs/BIO2SPEC_PRODUCTION.md) · [時間条件の検証](docs/io-timing/README.md) · [旧提出版の4分周器とI²Cの手順](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README_ja.md#demo-fpga) · [Apache-2.0](LICENSE)
