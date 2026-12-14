# bio2rtl — Baochip Hackathon 2026

[English](README.md) · [準備](#environment) · [1. Dabao](#dabao) · [2. FPGA](#demo-fpga) · [3. 専用IC](#demo-ic) · [4. TR-1um](#demo-asic) · [検証結果](#results) · [回路の再生成](#rebuild)

**bio2rtlは、BaochipのBIOで試作した機能をFPGAやASICの回路に変換します。** BIOはメインCPUとは独立に端子を読み書きするプログラマブルな入出力回路です。部品選定機能の **bio2spec**（`bio2rtl spec`）は、BIOの機械語を解析し、市販の専用ICの組み合わせや、端子数や処理速度から見たマイコンの候補を示します。

最初はカウンタがおすすめです。Dabaoで動かした後、同じ信号をFPGAと市販ICにも送り、出力を比べます。最後に、専用チップにしたときの回路図をXschemで開きます。

| デモ | 何を確かめるか | Dabao単体で使うもの |
|---|---|---|
| [8ビットカウンタ](examples/counter_capture_8bit/) | 指示があったときだけ表示を更新する。6回数えて表示し、さらに3回数えても表示は6のまま | ジャンパ線3本、LEDと抵抗を8組 |
| [直列入力の8ビットPDM](examples/serial_pdm_8bit/) | 8ビットの設定値に応じて出力がHighになる割合を変え、パルス密度変調（PDM）でLEDを調光する | ジャンパ線5本、LEDと抵抗を1組 |

> **実機では未確認です。** 以下のLED表示と波形は期待値です。[シミュレーションと検証結果](#results)

[各回路のbio-sim用Cソースとビルド手順](examples/BIO_SIM_SOURCES.md)

<a id="environment"></a>

## 準備

- **手順1～3**　[Windowsの準備と初回書き込みの注意点](docs/SETUP.md#windows)を確認し、PowerShellを使います。
- **手順4と `bio2rtl build`**　XschemとTR-1umのライブラリを使える[ISHI会のWSL](docs/SETUP.md#ishi)を推奨します。
- **`bio2rtl spec` と `bio2rtl deploy`**　[通常のUbuntu WSL](docs/SETUP.md#ubuntu)でも使えます。

<a id="get-files"></a>

作業用フォルダでPowerShellを開き、デモ一式を取得します。

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
```

<a id="dabao"></a>

## 1. DabaoでBIOの動作を確かめる

両デモで同じコンソールを使います。DabaoのメインCPUが試験信号を出力します。`test close` で端子を解放すれば、ファームウェアを書き換えずにデモを切り替えられます。

<a id="xous-console"></a>

### 1.1 検証したXousを取得する

PowerShellでbio2rtlと同じ親ディレクトリから実行します。イメージ署名には公式のバージョンタグが必要です。表示されたSHAを確認してビルドしてください。

```powershell
git clone --branch fix/dabao-bio-upload --single-branch https://github.com/doraneko94/xous-core.git
cd xous-core
git fetch --tags https://github.com/betrusted-io/xous-core.git dev
git checkout --detach 13140b2150d0ebbfe246316aa3c80c115b2e9425
git rev-parse HEAD
```

**エクスプローラー**で [`bio2rtl/examples/dabao-console/replacement/`](examples/dabao-console/replacement/) を開き、中の **`apps-dabao` フォルダ**を **`xous-core` 直下**にコピーします。同名ファイルは上書きしてください。標準の `test` に、メインCPUのGPIOから試験信号を出す操作が加わります。

<a id="xous-build"></a>

### 1.2 XousをビルドしてDabaoに書き込む

`xous-core` 直下で実行します。

```powershell
cargo xtask dabao dabao-console
```

<a id="xous-flash"></a>

1. ジャンパ線とLEDを外し、**PROG** を押しながらDabaoをUSBでPCにつなぎます。
2. `xous-core/target/riscv32imac-unknown-xous-elf/release/` にある **`loader.uf2`、`xous.uf2`、`apps.uf2`** をまとめて **`BAOCHIP`** ドライブにドラッグ＆ドロップします。
3. コピーが終わったらドライブを安全に取り外し、USBをつないだまま **PROG** を押します。

<a id="bio-loader"></a>

### BIOプログラムを転送する

以降のPowerShellコマンドは `bio2rtl` フォルダで実行します。初回は[修正版のbio-loader](https://github.com/doraneko94/bio-loader/tree/65b53254c126c10c66263656139eb51b200167ed)をインストールします。機器が転送を拒否すると、理由の全文を表示して終了します。pipxで旧版を導入済みなら `install` の後に `--force` を付けます。

```powershell
pipx install "git+https://github.com/doraneko94/bio-loader.git@65b53254c126c10c66263656139eb51b200167ed"
```

<a id="bio-upload"></a>

以下の `COM7` は、デバイスマネージャーの「ポート（COMとLPT）」に表示されるDabaoのポート名に置き換えます。**初回とデモの切り替え時は、配線を外した状態で[カウンタ](#demo-1-counter-with-capture-register)か[PDM](#demo-2-serial-input-pulse-density-modulator)のどちらか一方を転送します。**

同じ配線で再試験するときは、転送コマンドの末尾に `--console` を付けます。`Reload complete`、`Console ready` の順に表示されたら、そのまま[カウンタ](#counter-commands)または[PDM](#pdm-commands)の試験コマンドを入力できます。

[Dabaoの端子図](https://baochip.github.io/dabao/pinout/)で端子名を確認できます。配線時は、各出力と低電流LEDのアノードの間に2.2 kΩの抵抗を1本ずつ入れ、カソードをGNDにつなぎます。

<a id="demo-1-counter-with-capture-register"></a>

### A. カウンタの値をLEDに表示する

**PowerShell** で[カウンタの機械語](examples/counter_capture_8bit/program.bin)を転送します。

```powershell
bio-loader --port COM7 --code examples/counter_capture_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PC0,PC1,PC2,PC3,PC7,PC8,PC10,PC11'
```

`Reload complete` が表示されたらUSBを抜き、Dabao上の次の3組をジャンパ線でつなぎます。

| 信号 | CPU出力 | BIO入力 |
|---|---|---|
| COUNT | PB5 | PB1 |
| CAPTURE | PC12 | PB2 |
| RESET | PB11 | PB3 |

LEDを次の端子につなぎます。D0が最下位ビットです。

| LED | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 |
|---|---|---|---|---|---|---|---|---|
| BIO出力 | PC11 | PC10 | PC8 | PC7 | PC3 | PC2 | PC1 | PC0 |

USBをつなぎ直し、**PowerShell** からDabaoのコンソールを開きます。

```powershell
bio-loader --port COM7 --console
```

<a id="counter-test"></a>

`Console ready` が表示されたら、**Dabaoのコンソール**で保存済みのBIOプログラムと端子設定を読み込みます。

```text
bio reload
```

**`BIO load successful`** が表示されたら、以下を上から1行ずつ実行します。

<a id="counter-commands"></a>

| コマンド | 計数値 | LED表示（16進数） | 点灯するLED |
|---|---:|---|---|
| `test counter reset` | 0 | `00` | なし |
| `test counter count 6` | 6 | `00` | なし |
| `test counter capture` | 6 | `06` | D1、D2 |
| `test counter count 3` | 9 | `06` | D1、D2 |
| `test counter capture` | 9 | `09` | D0、D3 |
| `test counter reset` | 0 | `00` | なし |
| `test close` | — | — | — |

`test counter count` は1パルスを送ります。**3回追加してもLEDは `06` のままです。次の `capture` で `09` に変わります。** `Released` が出たらCtrl+CでPowerShellに戻ります。

[次はFPGAで比較する](#demo-fpga) · [PDMに切り替える](#recovery) · [配線の詳細](examples/counter_capture_8bit/README.md#pins)

<a id="demo-2-serial-input-pulse-density-modulator"></a>

### B. 直列入力のPDMでLEDの明るさを変える

**PowerShell** で[直列PDMの機械語](examples/serial_pdm_8bit/program.bin)を転送します。

```powershell
bio-loader --port COM7 --code examples/serial_pdm_8bit/program.bin --quantum 50KHz --pads 'PB1,PB2,PB3,PB11,PB12,PC0'
```

`Reload complete` が表示されたらUSBを抜き、次の5組をジャンパ線でつなぎます。LEDは **PC0（PDM_OUT）** につなぎます。

| 信号 | CPU出力 | BIO入力 |
|---|---|---|
| DATA | PB5 | PB1 |
| SHIFT_CLK | PC12 | PB2 |
| LATCH | PB4 | PB3 |
| RESET_n | PC10 | PB11 |
| TICK | PC11 | PB12 |

USBをつなぎ直し、**PowerShell** からDabaoのコンソールを開きます。

```powershell
bio-loader --port COM7 --console
```

<a id="pdm-test"></a>

`Console ready` が表示されたら、**Dabaoのコンソール**で保存済みのBIOプログラムと端子設定を読み込みます。

```text
bio reload
```

**`BIO load successful`** が表示されたら、以下を上から1行ずつ実行します。

<a id="pdm-commands"></a>

```text
test serialpdm level 0
```

最初の `level` が8ビットの設定値を送信して確定し、自動でTICKを開始します。数秒おきに設定値を変え、LEDの明るさを比べます。

| コマンド | 256回のTICKのうち出力がHighになる回数 |
|---|---:|
| `test serialpdm level 64` | 64 |
| `test serialpdm level 128` | 128 |
| `test serialpdm level 192` | 192 |
| `test serialpdm level 255` | 255 |
| `test serialpdm level 0` | 0 |

測定器を使う場合は **PC11（TICK）** と **PC0（PDM_OUT）** を同時に観測します。`level 128` ではTICKの立ち上がりごとにHighとLowが交互に現れます。

`level 0` で消灯したら、TICKを止めて端子を解放します。

```text
test close
```

`Released` が出たらCtrl+CでPowerShellに戻ります。

[次はFPGAで比較する](#demo-fpga) · [配線の詳細](examples/serial_pdm_8bit/README.md#pins)

`test serialpdm reset` は累積誤差と出力をクリアします。TICKが動作中なら、現在の設定値で再開します。

<a id="recovery"></a>

BIO自体を試験する場合は、`BIO load successful` を確認してからLEDを観測します。ロードに失敗した場合は[エラー時の対処](examples/dabao-console/README.md#restore)を参照してください。

最初の試験信号コマンドでホストCPUのGPIOを確保し、初期レベルを設定します。デモの実行中にBIOを再設定する場合や、コンソールを閉じる場合は、先に `test close` で端子を解放してください。Ctrl+Cだけでは端子は解放されません。

**デモを切り替える場合**　`test close` が成功したらUSBを抜き、ジャンパ線とLEDをすべて外します。USBをつなぎ直して[次のBIOプログラムを転送](#bio-upload)します。UF2の再書き込みは不要です。[エラー時の対処と復元](examples/dabao-console/README.md#restore)

<a id="demo-fpga"></a>

## 2. FPGAに書き込み、Dabaoと出力を比べる

手順1と同じBIOプログラムをDabaoに残し、そこから生成した回路をULX3S 85Kに書き込みます。

### 試験信号を分岐する

1. `test close` の後に両基板の電源を切ります。Dabao上のジャンパ線とLEDは残します。
2. DabaoのGNDをULX3SのJ1-4（GND）につなぎます。v3.0.8／v3.1.8ではJ1の角形パッドが1番です。
3. 下表の信号を分岐し、**FPGAへの書き込みが終わるまで分岐先の信号線は切り離しておきます。** 両基板はそれぞれUSBから給電します。電源端子同士や出力同士をつないだり、未給電の基板に信号を送ったりしないでください。

| DabaoのCPU出力 | カウンタ → ULX3S | PDM → ULX3S |
|---|---|---|
| PB5 | COUNT → J1-6 | DATA → J1-6 |
| PC12 | CAPTURE → J1-8 | SHIFT_CLK → J1-8 |
| PB11 | RESET → J1-7 | — |
| PB4 | — | LATCH → J1-7 |
| PC10 | — | RESET_n → J1-10 |
| PC11 | — | TICK → J1-9 |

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

FPGAまたは専用ICだけを試す場合は、コンソールを開き、そのまま[カウンタ](#counter-commands)または[PDM](#pdm-commands)のコマンドを実行できます。BIOが未ロードでもホストCPUが試験信号を出します。BIOの出力も比較する場合は、次の手順でBIOを再ロードします。

PowerShellで `COM7` をDabaoのポートに置き換えて接続します。

```powershell
bio-loader --port COM7 --console
```

`Console ready` が表示されたら、**Dabaoのコンソール**で保存済みのBIOプログラムと端子設定を読み込みます。

```text
bio reload
```

**`BIO load successful`** が表示されたら、下表のリンクから使用中のデモを選び、試験信号を送り、終わったら `test close` で端子を解放します。Dabaoと比較先の出力は別々に観測します。

| 操作 | FPGAの観測点 | 手順3の専用ICの観測点 | 期待する結果 |
|---|---|---|---|
| [カウンタの操作](#counter-commands) | LED0～7 | U2の2・5・6・9・12・15・16・19番（D0順） | リセットから順に `00 → 00 → 06 → 06 → 09 → 00`。3回追加しても次のCAPTUREまで表示が変わらない |
| [PDMの操作](#pdm-commands) | LED0 | U5の2番 | `level 128` でHighとLowが交互に現れる。設定が一定なら256 TICK中のHighの回数は設定値と一致する |

PDMのLEDは明るさの変化を確認する目安です。回数を測るときは、TICKと各出力の波形を同時に記録し、各立ち上がりの後で出力が安定した時点の値を比べます。

<a id="demo-ic"></a>

## 3. 市販の専用ICで回路を組み、Dabaoと出力を比べる

<a id="reports"></a>

### bio2specが選んだ部品を確認する

エクスプローラーでデモの `report.html` を選び、ブラウザで開きます。

- カウンタ　`examples/counter_capture_8bit/report/report.html`
- PDM　`examples/serial_pdm_8bit/report/report.html`

**Discrete IC solutions** で回路全体を実現する候補を開き、**Physical wiring diagram** で端子番号を見ます。カウンタでは、数える回路（F1）、値を保持する回路（F2）、リセット信号を反転する回路を3個のICで実現します。

![カウンタの解析結果。GPIO1の立ち下がりで数え、GPIO2の立ち上がりでその値を保持し、8本の端子に出力する](examples/counter_capture_8bit/report/architecture.svg)

図のGPIO1、GPIO2、GPIO3は、DabaoのPB1（COUNT）、PB2（CAPTURE）、PB3（RESET）に対応します。

### 電源を切って配線する

手順2の `test close` を済ませ、両基板の電源を切ってULX3Sへの配線を外します。Dabao上のジャンパとLEDは残します。**実際に組むときは下表の全端子配線表を使います。** PDMではレポートのSN74HC595NとSN74HC175Nに対応する東芝製品を使います。

| デモ | 配線表で使用する部品 | 信号の条件 |
|---|---|---|
| [カウンタの全端子](examples/counter_capture_8bit/wiring.md) | SN74HC393N、SN74HC273N、SN74HC04N 各1個 | COUNTの変化が上位桁まで伝わってからCAPTUREを入れる |
| [PDMの全端子](examples/serial_pdm_8bit/wiring.md) | TC74HC595AP(F)、SN74HC273N、TC74HC175AP(F) 各1個、CD74HC283E 2個 | 8ビットを転送してからLATCHを入れ、加算結果が落ち着いてからTICKを入れる |

1. ICごとに3.3 Vを供給し、電源端子とGNDの間に100 nFを1個ずつ置きます。DabaoのGNDとIC側のGNDをつなぎます。別電源の3.3 V端子同士はつなぎません。
2. [カウンタ](examples/counter_capture_8bit/README.md#pins)または[PDM](examples/serial_pdm_8bit/README.md#pins)の表に従ってCPU出力を分岐します。例えばカウンタのCOUNTは、PB5からPB1とU1の1番に送ります。
3. 各入力に10 kΩの抵抗を1本ずつ付けます。抵抗の反対側は、カウンタのCOUNTだけを3.3 Vに、CAPTUREとRESET、およびPDMの5入力はGNDにつなぎます。IC出力にはDabaoとは別のLEDと抵抗、または測定器を使います。
4. **NCは開放します。PDMのU5（TC74HC175AP）の10番は出力です。GNDにはつなぎません。**

### 手順2と同じ試験信号を送る

Dabaoと専用ICの両方に給電し、[手順2と同じ方法で出力を比較します](#compare)。このときも、`bio reload` を実行して `BIO load successful` が表示されてから試験信号を送ります。`test close` が成功したら電源を切り、配線を外します。

<a id="demo-asic"></a>

## 4. TR-1umの回路図をXschemで開く

**[ISHI会のWSL](docs/SETUP.md#ishi)のBash** で、同梱の回路図を開きます。手順3で複数のICに分けた機能を、1チップの中でどう実現するかを確認できます。

1. WSLで[提出版を取得](#get-files)し、`cd bio2rtl` で移動します。
2. [XschemとTR-1umのライブラリを確認](docs/SETUP.md#pdk)します。
3. カウンタは次のとおり実行します。PDMは先頭行を `NAME=serial_pdm_8bit` に変更します。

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

[4分周器（Clock Divider）](examples/clock_divider_by4/)と[2ビットI²C GPIOエキスパンダ](examples/i2c_gpio_2bit/)は、TR-1umでレイアウトまで完了しています。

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

[UF2のビルド記録](examples/dabao-console/README.md#build-verification) · [転送前の試験](docs/practical/preflight.md) · [両デモのRTLと再現手順](docs/practical/listing-cli.md) · [レポートの検証記録](docs/report-design/corrections/README.md) · [31本のBIOプログラムの検証結果](docs/qualification/README.md)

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

[コマンド一覧](docs/CLI.md) · [部品選定の仕組み](docs/BIO2SPEC_ALLOCATION.md) · [マイコンへの割り当て例](docs/BIO2SPEC_PRODUCTION.md) · [CPU処理速度の推定条件とコンパイル後の比較](docs/BIO2SPEC_OFFLINE_CPU.md) · [時間条件の検証](docs/io-timing/README.md) · [旧提出版の4分周器とI²Cの手順](https://github.com/doraneko94/bio2rtl/blob/66b0773ad3ef8dcc3a874a64419a3c85931bdb34/README_ja.md#demo-fpga) · [Apache-2.0](LICENSE)
