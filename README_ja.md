# bio2rtl — Baochip Hackathon 2026

[English](README.md) · [準備](#environment) · [1. Dabao](#dabao) · [2. FPGA](#demo-fpga) · [3. 専用IC](#demo-ic) · [4. TR-1um](#demo-asic) · [検証結果](#results) · [回路の再生成](#rebuild)

**bio2rtlは、BaochipのBIOで試作した機能をFPGAやASICの回路に変換します。** BIOはメインCPUとは独立に端子を読み書きするプログラマブルな入出力回路です。部品選定機能の **bio2spec**（`bio2rtl spec`）は、BIOの機械語を解析し、市販の専用ICの組み合わせや、端子数や処理速度から見たマイコンの候補を示します。

**最初はカウンタがおすすめです。** 1つのデモを選び、Dabaoで動かします。次にDabaoから同じ試験信号をFPGAと専用ICに順に送り、BIOと出力を比べます。最後に、TR-1umの標準セルで実現した回路をXschemで見ます。

| デモ | 何を確かめるか | Dabao単体で使うもの |
|---|---|---|
| [8ビットカウンタ](examples/counter_capture_8bit/) | 指示があったときだけ表示を更新する。6回数えて表示し、さらに3回数えても表示は6のまま | ジャンパ線3本、LEDと抵抗を8組 |
| [直列入力の8ビットPDM](examples/serial_pdm_8bit/) | 8ビットの設定値に応じて出力がHighになる割合を変え、パルス密度変調（PDM）でLEDを調光する | ジャンパ線5本、LEDと抵抗を1組 |

> **検証状況**　両デモともシミュレーションと回路生成まで確認済みです。Dabao、ULX3S、市販ICでの動作は未確認です。以下の表示と波形は実機試験の期待値です。[検証条件と結果](#results)

<a id="environment"></a>

## 準備する環境とファイル

- **手順1～3はWindowsのPowerShell** で進めます。試験信号を出すコンソールを組み込んで、Dabao用のXousをビルドします。BIOの機械語、FPGAの書き込みファイル、専用ICの配線表は同梱しています。
- **手順4は[ISHI会のWSL](docs/SETUP.md#ishi)** を推奨します。XschemとTR-1umの設計用ライブラリ（PDK）を使います。`bio2rtl build` で回路を作り直す場合もこの環境が便利です。
- 解析や汎用RTLの生成には[通常のUbuntu WSL](docs/SETUP.md#ubuntu)でも十分です。ISHI会のWSLがあればUbuntuを別に用意する必要はありません。

<a id="get-files"></a>

[Windowsの準備](docs/SETUP.md#windows)を済ませ、**PowerShell** で提出版を取得します。以降、PowerShellのコマンドは `bio2rtl` の直下で実行します。

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

すでに取得済みなら、`git branch --show-current` で `submission/hackathon-2026` を確認します。作業中の変更を保存してから `git pull --ff-only` で更新できます。[提出版のZIP](https://github.com/doraneko94/bio2rtl/archive/refs/heads/submission/hackathon-2026.zip)にも機械語や回路図が入っています。

<a id="dabao"></a>

## 1. DabaoでBIOの動作を確かめる

Dabao 1枚で試験信号を出し、BIOの応答を観測します。メインCPUとBIOで別々のプログラムが動くため、書き込みを2回に分けます。

1. **メインCPUで試験信号を出す。** Xousのコンソールに `test counter` または `test serialpdm` を追加し、ビルドしたUF2ファイル3点をUSBドライブ `BAOCHIP` にコピーします。
2. **BIOで信号を読み、LEDを制御する。** Dabaoを通常起動し、Windowsから `bio-loader` でデモの `program.bin` をUSBシリアル経由で送ります。

**配線は両方の書き込みが終わってから行います。** 電源を切り、ジャンパ線、LED、外部回路を外しておきます。デモを切り替えるときも同様です。Dabaoの27番ピンはカウンタではRESET出力、PDMではRESET_n入力です。

<a id="xous-console"></a>

### 1.1 dabao-consoleの `test` にデモ用コマンドを追加する

Xousのソース一式（`xous-core`）にある [標準のtest.rs](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/test.rs) には、今回のデモ用コマンドがありません。そこで、選んだデモの `test.rs` に置き換え、GPIOを操作するRustファイルを1つ追加します。コピー先は `xous-core/apps-dabao/dabao-console/src/cmds/` です。

| デモ | 置き換えるファイル | 追加するファイル | Dabaoで使えるようになるコマンド |
|---|---|---|---|
| カウンタ | [test.rs](examples/counter_capture_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs) | [counter.rs](examples/counter_capture_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/counter.rs) | `test counter` |
| PDM | [test.rs](examples/serial_pdm_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/test.rs) | [serialpdm.rs](examples/serial_pdm_8bit/dabao-console/replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs) | `test serialpdm` |

**WindowsのPowerShell** で `bio2rtl` の直下から始めます。現在の提出版では1つのコンソールに1種類のデモを組み込みます。次の2つのうち、選んだデモのブロックだけを実行します。以降も同じPowerShellを使います。

**カウンタ**

```powershell
$Demo = 'counter_capture_8bit'
$Module = 'counter.rs'
```

**PDM**

```powershell
$Demo = 'serial_pdm_8bit'
$Module = 'serialpdm.rs'
```

**ここからは共通です。** 次のコマンドで、Windowsの一時フォルダにデモ専用の `xous-core` を取得し、上表の2ファイルをコピーします。既存の開発環境のソースは変更しません。

```powershell
$Work = Join-Path $env:TEMP ("xous-" + [guid]::NewGuid())
git clone https://github.com/doraneko94/xous-core.git $Work
if ($LASTEXITCODE) { throw "Xous clone failed" }
git -C $Work checkout --detach 3fb952f0f81d83ed8dd44f57a6a68ec42f298578
if ($LASTEXITCODE) { throw "Xous checkout failed" }

$Rel = 'apps-dabao/dabao-console/src/cmds'
$Src = "examples/$Demo/dabao-console/replacement/$Rel"
$Dst = Join-Path $Work $Rel
Copy-Item -LiteralPath "$Src/test.rs", "$Src/$Module" -Destination $Dst -ErrorAction Stop
git -C $Work status --short -- $Rel
```

`test.rs` に `M`、`counter.rs` または `serialpdm.rs` に `??` が付いていれば、置き換えと追加ができています。

<a id="xous-build"></a>

### 1.2 XousをビルドしてUF2ファイルを3つ作る

引き続きPowerShellで実行します。ビルド中だけ作業場所を `$Work` に移し、終了後に `bio2rtl` に戻ります。初回にXous用ツールチェーンのインストールを求められたら、[環境構築ガイド](docs/SETUP.md#windows)に従います。

```powershell
Push-Location -LiteralPath $Work -ErrorAction Stop
try {
    cargo xtask dabao dabao-console
    if ($LASTEXITCODE) { throw "Xous build failed" }
} finally {
    Pop-Location
}
```

ビルドが成功したら、次のコマンドで3ファイルの名前とサイズを確認します。エクスプローラーでXousの出力先（`$Release`）が開きます。

```powershell
$Release = Join-Path $Work 'target/riscv32imac-unknown-xous-elf/release'
Get-Item -LiteralPath "$Release/loader.uf2", "$Release/xous.uf2", "$Release/apps.uf2" -ErrorAction Stop |
    Select-Object Name, Length
explorer.exe $Release
```

| ファイル | Dabao内の書き込み先 | 役割 |
|---|---|---|
| `loader.uf2` | RRAMのXousローダー領域 | Xousカーネルを起動する |
| `xous.uf2` | RRAMのカーネル領域 | XousカーネルとUSBなどの基本サービスを動かす |
| `apps.uf2` | RRAMのアプリ領域 | 手順1.1で変更した `dabao-console` を動かす |

RRAMは電源を切っても内容を保持するメモリです。[書き込み先は各UF2に記録されています](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/tools/src/sign_image.rs#L554-L569)。`loader.uf2` はXous用で、USBから書き込みを受け付ける `boot1` は更新しません。

<a id="xous-flash"></a>

### 1.3 3つのUF2をDabaoに書き込む

> **書き込み前の注意**　開発用のDabaoを使ってください。[Xousの説明](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md#L83-L93)によると、開発者鍵で署名したイメージを初めて起動すると、工場出荷時の秘密情報が消去され、開発用端末への移行が記録されます。元のUF2を書き戻しても、この変更は取り消せません。

元の構成に戻す予定があれば、以前使ったUF2一式、BIOの機械語、端子設定、Quantum周波数をPCに保存しておきます。`BAOCHIP` は書き込み用のドライブで、現在のファームウェアを取り出すことはできません。

1. 信号線を外したDabaoの **PROG** ボタンを押しながら、データ通信対応のUSBケーブルでPCにつなぎます。エクスプローラーに **BAOCHIP** ドライブが現れたらボタンを離します。
2. 手順1.2で開いたフォルダから **`loader.uf2`、`xous.uf2`、`apps.uf2` の3つ**を選び、`BAOCHIP` ドライブの直下にコピーします。3つとも今回のビルドで生成したものを使います。欠けている場合やコピーに失敗した場合は、次へ進まず原因を確認してください。
3. コピー完了後、Windowsでドライブを安全に取り外します。USBケーブルをつないだまま **PROG** をもう一度押し、Xousを起動します。次に使うのはUSBシリアルのCOMポートです。

[Xousの手順](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md#L8-L14)では、書き込み済みのローダーとカーネルに変更がないと確認できる場合に限り、2回目以降は `apps.uf2` だけを更新できます。初回や版が不明な場合は3点すべてを書き込みます。

<a id="bio-loader"></a>

### 1.4 USBシリアルでコンソールの動作を確認する

ここからは通常起動したDabaoと通信します。Windowsに[修正版のbio-loader](https://github.com/doraneko94/bio-loader/tree/d8ab3c70cd82f07390c69fab6192cf5c5fc69a35)を用意します。複数行の応答をまとめて受信しても表示が欠けない版です。新規か更新かに応じて、次のどちらか一方を実行します。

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

他のシリアル端末を閉じます。PowerShellで次のコマンドを実行し、デバイスマネージャーの「ポート（COMとLPT）」と照合してDabaoのポート番号を確認します。

```powershell
[IO.Ports.SerialPort]::GetPortNames()
```

`COM7` を実際のポート番号に置き換えて実行します。

```powershell
$Port = 'COM7'
bio-loader --port $Port --console
```

`Console ready` が出たら、**Dabaoのコンソール** で `test` と入力します。ヘルプにカウンタなら `test counter`、PDMなら `test serialpdm` が表示されることを確認します。違う場合は[手順1.1](#xous-console)で選んだファイルと、書き込んだ `apps.uf2` を確認します。確認後、プロンプトで **Ctrl+C** を押し、PowerShellに戻ります。

<a id="bio-upload"></a>

### 1.5 BIOに機械語を転送し、配線して試す

ここで使う `program.bin` は `bio2rtl` に同梱した **BIO用の機械語**です。`BAOCHIP` ドライブにはコピーしません。PowerShellから `bio-loader` を使ってCOMポートに送り、Dabaoの [BIOローダー](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs#L150-L248) が機械語をBIOの命令メモリに読み込んで実行します。再起動すると、保存済みの機械語と端子・周波数の設定が再び読み込まれます。

**信号線を外したまま転送 → 電源を切って配線 → 再接続して操作**の順に進めます。50 kHzはBIOの入力読み取り周期を20 µsにする指定です。PDMで使うTICKの目標周波数は別に設定されています。

以下の表では **[Dabaoの物理ピン番号](https://baochip.github.io/dabao/pinout/)** を使います。USBコネクタを上にして基板の表を見ます。低電流LEDのアノードを2.2 kΩの抵抗を介して出力ピンに、カソードをGND（33番）につなぎます。抵抗はLEDごとに1本使います。複数端子の合計許容電流は未確認です。負荷を抑える場合は入力インピーダンスの高い測定器を使ってください。

**選んだデモの手順だけを実行します。** [カウンタ](#demo-1-counter-with-capture-register) ｜ [PDM](#demo-2-serial-input-pulse-density-modulator)

<a id="demo-1-counter-with-capture-register"></a>

#### A. カウンタの転送・配線・操作

[プログラム](examples/counter_capture_8bit/program.S)はCOUNTの立ち下がりで1を加え、CAPTUREの立ち上がりでその時点の値を保存します。LEDが示すのは保存した値です。RESETがHighになると計数値と保存値の両方が0になります。

**WindowsのPowerShell** で、[カウンタ用の機械語](examples/counter_capture_8bit/program.bin)（160バイト）と端子・周波数の設定をDabaoへ送ります。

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

<a id="counter-test"></a>

**Dabaoのコンソール**　`Console ready` が表示されたら、下表のコマンドを1行ずつ入力します。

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

[2. FPGAで比較](#demo-fpga) · [3. 専用ICで比較](#demo-ic) · [4. TR-1umを表示](#demo-asic) · [配線の詳細](examples/counter_capture_8bit/README.md#pins) · [トラブル対処と復元](#recovery)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

#### B. PDMの転送・配線・操作

[プログラム](examples/serial_pdm_8bit/program.S)は8ビットの設定値を上位ビットから順に受け取り、LATCHの立ち上がりで確定します。TICKが立ち上がるたびに、前回の計算で残った下位8ビットに設定値を加えます。和が256以上なら出力をHighにし、下位8ビットを次回に引き継ぎます。

**WindowsのPowerShell** で、[PDM用の機械語](examples/serial_pdm_8bit/program.bin)（172バイト）と端子・周波数の設定をDabaoへ送ります。カウンタの配線はすべて外しておきます。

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

<a id="pdm-test"></a>

**Dabaoのコンソール**　`Console ready` が表示されたら、次のコマンドを順に入力します。設定値の転送とリセットの両方が済むと `start` が使えます。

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

`Host pads released` が出たらプロンプトでCtrl+Cを押します。

[2. FPGAで比較](#demo-fpga) · [3. 専用ICで比較](#demo-ic) · [4. TR-1umを表示](#demo-asic) · [配線の詳細](examples/serial_pdm_8bit/README.md#pins)

<a id="recovery"></a>

<details>
<summary>コンソールのトラブル対処と元の構成への復元</summary>

| 症状 | 確認すること |
|---|---|
| COMポートが見つからない | `BAOCHIP` が表示されている間は書き込みモードです。通常起動後にポートを調べ直し、他の端末を閉じます。 |
| `test` の使い方だけが返る | `test` と入力して、`counter` と `serialpdm` のどちらが表示されるか確認します。デモが違う場合は[切り替え手順](#dabao)に戻ります。合っている場合はサブコマンドと引数を確認します。 |
| 操作後に応答が見えない | 操作済みの可能性があります。`count` を繰り返すと重複して数えるため、信号を確認してからリセットし、既知の状態から再試験します。 |
| `Host pads unavailable` | SD、QSPI、I²Cなどと共有する端子があります。ほかの利用者を確認し、競合が解消するまで試験を中断します。 |
| `Host pad release failed` | 同じデモの `close` を再実行します。解放に成功してから端末を終了します。 |

**デモを切り替える場合**　現在のデモを `close` で終了し、端子が解放されたことを確認します。Ctrl+CでPowerShellに戻り、電源を切って配線を外します。現在はデモごとにコンソールが異なるため、[手順1.1](#xous-console)で別のデモを選び、Xousの更新とBIOの転送を行います。

**元の構成を復元する場合**　電源を切って試験配線を外し、[手順1.3](#xous-flash)と同じ方法で保存しておいた元のUF2一式を書き戻します。元のBIOは、以前使用した転送方法で元の端子と周波数を指定して読み込みます。

</details>

<a id="demo-fpga"></a>

## 2. FPGAに書き込み、Dabaoと出力を比べる

**WindowsのPowerShell** で、選んだデモの `fpga/top.bit` をULX3S 85Kに書き込みます。これはBIOの機械語から生成した回路に、基板のクロックやLEDへの接続を加えて合成したファイルです。Dabaoでは、手順1で準備したXousとBIOプログラムを引き続き使います。

### 試験信号を分岐する

1. 手順1の `close` を済ませて両基板の電源を切ります。Dabaoのホスト出力とBIO入力をつなぐジャンパとLEDは残します。
2. ULX3S（v3.0.8／v3.1.8）のJ1は角形パッドが1番です。Dabaoの33番とJ1-4（GND）をつなぎます。
3. 下表の信号をDabaoのホスト出力から分岐します。**FPGA側の信号線は、書き込みが終わるまでジャンパやスイッチで切り離しておきます。** 各基板には別々にUSBから給電します。電源端子同士や出力同士をつながず、未給電の基板に信号を入れないでください。

| デモ | Dabaoのホスト出力 → ULX3Sの入力 | 観測する出力 |
|---|---|---|
| カウンタ | COUNT 35 → J1-6、CAPTURE 2 → J1-8、RESET 27 → J1-7 | LED0～7がD0～7に対応 |
| PDM | DATA 35 → J1-6、SHIFT_CLK 2 → J1-8、LATCH 34 → J1-7、RESET_n 5 → J1-10、TICK 4 → J1-9 | LED0がPDM_OUT |

### ULX3Sに書き込む

[Windows版openFPGALoader](docs/SETUP.md#programmer)を用意します。ULX3SのFTDI側USBをつなぎ、`openFPGALoader -b ulx3s --detect` で対象を確認します。次のうち、**手順1のデモに対応するコマンドだけ**を実行します。

**カウンタ**

```powershell
openFPGALoader -b ulx3s -m examples/counter_capture_8bit/fpga/top.bit
```

**PDM**

```powershell
openFPGALoader -b ulx3s -m examples/serial_pdm_8bit/fpga/top.bit
```

`-m` は揮発性のSRAMに書き込みます。電源を切ると内容が消えるため、**ULX3Sの電源は入れたまま**Dabaoを起動します。両基板に給電した状態で、試験を始める前に分岐した信号線を接続します。

<a id="compare"></a>

### FPGAと専用ICで共通の比較手順

WindowsのPowerShellでDabaoのCOM番号を確認し、必要なら `$Port` を更新して接続します。

```powershell
bio-loader --port $Port --console
```

`Console ready` が表示されたら、下表のリンク先にある操作を `init` から `close` まで繰り返します。Dabaoと比較先の出力はそれぞれ別に観測します。

| 操作 | FPGAの観測点 | 手順3の専用ICの観測点 | 期待する結果 |
|---|---|---|---|
| [カウンタの操作](#counter-test) | LED0～7 | U2の2・5・6・9・12・15・16・19番（D0順） | リセットから順に `00 → 00 → 06 → 06 → 09 → 00`。3回追加しても次のCAPTUREまで表示が変わらない |
| [PDMの操作](#pdm-test) | LED0 | U5の2番 | `level 128` でHighとLowが交互に現れる。設定が一定なら256 TICK中のHighの回数は設定値と一致する |

PDMのLEDは明るさの変化を確認する目安です。回数を測るときは、TICKと各出力の波形を同時に記録し、各立ち上がりの後で出力が安定した時点の値を比べます。

<a id="demo-ic"></a>

## 3. 市販の専用ICで回路を組み、Dabaoと出力を比べる

<a id="reports"></a>

### bio2specが選んだ部品を確認する

**WindowsのPowerShell** で、カウンタなら1行目、PDMなら2行目を実行します。`bio2rtl spec` で作成済みのレポートが開きます。HTMLの関連付けがエディタの場合は、下記の `report.html` をブラウザで開いてください。

```powershell
Start-Process .\examples\counter_capture_8bit\report\report.html
Start-Process .\examples\serial_pdm_8bit\report\report.html
```

**Discrete IC solutions** で回路全体を実現する候補を開き、**Physical wiring diagram** で端子番号を見ます。カウンタでは、数える回路（F1）、値を保持する回路（F2）、リセット信号を反転する回路を3個のICで実現します。

![カウンタの解析結果。GPIO1の立ち下がりで数え、GPIO2の立ち上がりでその値を保持し、8本の端子に出力する](examples/counter_capture_8bit/report/architecture.svg)

**カウンタの図の読み方**　GPIO1にパルスが入っても、GPIO2が立ち上がるまで表示は変わりません。GPIO3をHighにすると両方が0に戻ります。

### 電源を切って配線する

手順2の `close` を済ませ、両基板の電源を切ってULX3Sへの配線を外します。Dabao上のジャンパとLEDは残します。**実際に組むときは下表の全端子配線表を使います。** PDMではレポートのSN74HC595NとSN74HC175Nに対応する東芝製品を使います。

| デモ | 配線表で使用する部品 | 信号の条件 |
|---|---|---|
| [カウンタの全端子](examples/counter_capture_8bit/wiring.md) | SN74HC393N、SN74HC273N、SN74HC04N 各1個 | COUNTの変化が上位桁まで伝わってからCAPTUREを入れる |
| [PDMの全端子](examples/serial_pdm_8bit/wiring.md) | TC74HC595AP(F)、SN74HC273N、TC74HC175AP(F) 各1個、CD74HC283E 2個 | 8ビットを転送してからLATCHを入れ、加算結果が落ち着いてからTICKを入れる |

1. ICごとに3.3 Vを供給し、電源端子とGNDの間に100 nFを1個ずつ置きます。Dabaoの33番とIC側のGNDをつなぎます。別電源の3.3 V端子同士はつなぎません。
2. [カウンタ](examples/counter_capture_8bit/README.md#pins)または[PDM](examples/serial_pdm_8bit/README.md#pins)の表で、Dabaoのホスト出力とICの端子番号を対応させます。例えばカウンタのCOUNTはDabaoの35番から、BIO入力の29番とU1の1番に分岐します。
3. 各入力に10 kΩの抵抗を1本ずつ付けます。抵抗の反対側は、カウンタのCOUNTだけを3.3 Vに、CAPTUREとRESET、およびPDMの5入力はGNDにつなぎます。IC出力にはDabaoとは別のLEDと抵抗、または測定器を使います。
4. **NCは開放します。PDMのU5（TC74HC175AP）の10番は出力です。GNDにはつなぎません。**

### 手順2と同じ試験信号を送る

DabaoとICの両方に給電してから、[手順2の比較操作](#compare)を繰り返します。専用ICへの書き込みは不要です。試験が終わったら `close` でホスト端子を解放し、電源を切ってから配線を外します。[元のアプリとBIOに戻す手順](#recovery)

BIOとFPGAは一定間隔で入力を読み、市販ICは端子の変化に直接反応します。カウンタでは異なる信号の変化を10 ms以上離します。BIOは同じサンプルでCOUNTとCAPTUREを検出すると加算後の値を保存しますが、市販ICで同時に入力した場合の結果は保証できません。

<a id="demo-asic"></a>

## 4. TR-1umの回路図をXschemで開く

ここからは **[ISHI会のWSL](docs/SETUP.md#ishi)のBash** を使います。`bio2rtl build` がBIOの機械語から生成した回路を開きます。手順3で複数のICに分けて実現した機能を、1チップ上の標準セルでどう構成するかを確認します。回路図（`.sch`）は同梱しているので、Rustや合成ツールのインストールは不要です。

1. WSLにリポジトリがなければ、`cd ~` の後に[冒頭の取得コマンド](#get-files)をWSLで実行します。WindowsとWSLで `git rev-parse --short HEAD` が一致することを確認します。
2. WSLのリポジトリ直下で[XschemとPDKの場所を確認](docs/SETUP.md#pdk)します。PDKがない場合の取得手順もリンク先にあります。
3. 下のブロックはカウンタ用です。PDMを開く場合は先頭の行を `NAME=serial_pdm_8bit` に変更します。作業用の一時フォルダに回路図と設定ファイルをコピーし、PDKへのリンクを作ってから開きます。

```bash
NAME=counter_capture_8bit
SRC="examples/$NAME/asic/xschem"
SHEET="${NAME}_core.sch"
VIEW="$(mktemp -d)" &&
cp "$SRC/$SHEET" "$SRC/xschemrc.bio2rtl" "$VIEW/" &&
bash examples/prepare_demo_xschem.sh "$VIEW" &&
(cd "$VIEW" && xschem --rcfile xschemrc.bio2rtl "$SHEET")
```

| 開く回路図 | 入力側で探す信号 | 出力側で探す信号 |
|---|---|---|
| [counter_capture_8bit_core.sch](examples/counter_capture_8bit/asic/xschem/counter_capture_8bit_core.sch) | `COUNT`、`CAPTURE`、`FUNCTION_RESET` | 表示する値 `D0_O`～`D7_O` と各端子の出力許可 `D0_OE`～`D7_OE` |
| [serial_pdm_8bit_core.sch](examples/serial_pdm_8bit/asic/xschem/serial_pdm_8bit_core.sch) | `DATA`、`SHIFT_CLK`、`LATCH`、`RESET_n`、`TICK` | 出力値 `PDM_OUT_O` と出力許可 `PDM_OUT_OE` |

**回路図とレイアウトの進捗**　両デモの `.sch` では、標準セルとその接続を確認できます。TR-1umで物理レイアウトまで完了した別の作例は、[4分周器（Clock Divider）](examples/clock_divider_by4/)と[2ビットI²C GPIOエキスパンダ](examples/i2c_gpio_2bit/)です。リンク先は各作例のBIOプログラムと設計資料です。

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

- **証明済み**　機械語からの回路生成（L1）、内部状態の更新（L2）、初期化後の外部動作（L3）。[設定なしで生成するコア](docs/REBUILD_ja.md#portable-rtl)には、この時間条件の証明は含まれません。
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

[apps.uf2の照合値と転送前の試験](docs/practical/preflight.md) · [両デモのRTLと再現手順](docs/practical/listing-cli.md) · [レポートの検証記録](docs/report-design/corrections/README.md) · [31本のBIOプログラムの検証結果](docs/qualification/README.md)

<a id="rebuild"></a>
<a id="demo-bio2spec"></a>
<a id="portable-rtl"></a>
<a id="project-settings"></a>

## 自分のBIOプログラムからレポートや回路を生成する

**WSLのBash** で[CLIをインストール](docs/SETUP.md#install-cli)します。例として [counter.dis](examples/counter_capture_8bit/counter.dis) を空の作業フォルダにコピーし、そこで必要なコマンドを実行します。どちらも単独で使えます。

```bash
bio2rtl spec counter.dis
bio2rtl deploy counter.dis
```

- `spec` は `build/counter/spec/report.html` に機能図と部品候補を出力します。
- `deploy` は `build/counter/deploy/core.sv` に汎用RTLを出力します。FPGAへの書き込みには、基板のクロックや端子を接続して合成・配置配線した `top.bit` が必要です。

両デモの解析と汎用RTLの生成は `.dis` だけで実行できます。自分のプログラムでは、リンク後の機械語と命令を含む `.dis` を使います。汎用RTLを生成できるのは、一定周期でGPIOを読み、その周期ごとの状態変化を解析できるプログラムです。入力の読み取り時刻も検証する場合は、クロックと分周数の指定、検証データが必要です。

[両デモの入力と出力ファイル](docs/REBUILD_ja.md#files) · [レポートの読み方](docs/REBUILD_ja.md#report) · [設定ファイル](docs/REBUILD_ja.md#project-settings) · [シミュレーションからFPGA・TR-1umの再生成まで](docs/REBUILD_ja.md#rebuild)

[コマンド一覧](docs/CLI.md) · [部品選定の仕組み](docs/BIO2SPEC_ALLOCATION.md) · [マイコンへの割り当て例](docs/BIO2SPEC_PRODUCTION.md) · [時間条件の検証](docs/io-timing/README.md) · [旧提出版の4分周器とI²Cの手順](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README_ja.md#demo-fpga) · [Apache-2.0](LICENSE)
