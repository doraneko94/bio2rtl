# counter_capture_8bit — 同じBIOをDabao、ULX3S、3個のICで動かす

COUNTを6回動かしてもLEDは消えたままです。CAPTUREを1回入れるとD1・D2が点灯します。さらに3回数えても表示は変わらず、次のCAPTUREでD0・D3に切り替わります。Dabaoホストの3出力が全ターゲットの共通の刺激源です。

[機能回路図](report/architecture.svg) · [選定レポート HTML](report/report.html) · [JSON・番号付き配線](report/report.json) · [ULX3S 85K用ビットストリーム](fpga/top.bit) · [試験結果](verification.json)

## BIOの仕様と生成

[プログラム](program.S)はQuantum待機の後に3入力を一度に読みます。RESETがHighのサンプルでは計数値と保存値をともに0にし、COUNTとCAPTUREの履歴をその時の入力レベルに更新します。RESETがLowなら、COUNTの立下りで8ビット加算し、CAPTUREの立上りで計数値を保存します。両方が同じサンプルに入った場合は加算後の値を保存します。出力は保存値の8ビットです。初期履歴はCOUNT=1、CAPTURE=0、初期計数値・保存値は0です。ハードウェアの電源投入後には必ずRESETを1回入れてください。

リポジトリ直下で以下を実行します。通常の選定とRTL生成には同じ[160バイトの機械語](program.bin)の[逆アセンブル](program.dis)を使います。

```sh
cargo build --release --locked --bin bio2rtl
export BIO2RTL="$PWD/target/release/bio2rtl"
D=examples/counter_capture_8bit
"$BIO2RTL" spec "$D/program.dis" -o build/counter-demo/report
"$D/fpga/build.sh" build/counter-demo/ulx3s
```

1行目のビルド後、通常の選定はオフラインで実行できます。FPGAの再ビルドにはYosys、nextpnr-ecp5、Project TrellisのecppackをPATHに置きます。公式のエラッタ検査を含め、機械語から作り直す場合は次を実行します。Python、RV32I対応GNU binutils、公式bio-simを使用します。検査結果は[errata.json](errata.json)にあります。

```sh
git clone https://github.com/baochip/bio-sim.git build/bio-sim
git -C build/bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
export BIO_SIM="$PWD/build/bio-sim"
examples/counter_capture_8bit/build_bio.sh
```

## 配線

DabaoをUSBコネクタが上の表側から見て、公式ピンアウトの物理番号を使います。14本のGPIOとは別に、Dabao 33番を共通GNDにします。電源を切って配線します。DabaoとULX3SはそれぞれUSB給電し、両ボード間はGNDと3本の信号を接続します。専門ICには安定化3.3 Vを供給します。異なる電源の3.3 Vレール同士、または複数ターゲットのDATA出力同士を接続しないでください。[Dabao公式ピンアウト](https://baochip.github.io/dabao/pinout/) · [ULX3S回路図](https://github.com/emard/ulx3s)

| 用途 | 信号 | Dabao物理ピン | ポート | BIO番号 | 接続先 |
|---|---|---:|---|---:|---|
| ホスト出力 | COUNT | 35 | PB5 | 5 | Dabao 29、ULX3S J1-6/B11、U1.1 |
| ホスト出力 | CAPTURE | 2 | PC12 | 28 | Dabao 31、ULX3S J1-8/A10、U2.11 |
| ホスト出力 | RESET | 27 | PB11 | 11 | Dabao 32、ULX3S J1-7/A11、U1.2・U1.12・U3.1 |
| BIO入力 | COUNT | 29 | PB1 | 1 | Dabao 35からジャンパ |
| BIO入力 | CAPTURE | 31 | PB2 | 2 | Dabao 2からジャンパ |
| BIO入力 | RESET | 32 | PB3 | 3 | Dabao 27からジャンパ |
| BIO出力 | DATA0 | 14 | PC0 | 16 | 表示D0 |
| BIO出力 | DATA1 | 12 | PC1 | 17 | 表示D1 |
| BIO出力 | DATA2 | 11 | PC2 | 18 | 表示D2 |
| BIO出力 | DATA3 | 10 | PC3 | 19 | 表示D3 |
| BIO出力 | DATA4 | 9 | PC7 | 23 | 表示D4 |
| BIO出力 | DATA5 | 7 | PC8 | 24 | 表示D5 |
| BIO出力 | DATA6 | 5 | PC10 | 26 | 表示D6 |
| BIO出力 | DATA7 | 4 | PC11 | 27 | 表示D7 |

ホスト出力3本はIOXのGPIOとして駆動します。表のBIO番号は同一パッドの資源予約に使います。BIOがAF1で所有するのは入力3本と出力8本です。USB制御のPC13、シリアルコンソールのPB13/14、既存のクロック試験のPB4を空けました。PB11はI²C0、PC7/8/10/11/12はSD・QSPI、PC0～3はSPI2/PWM、PB1～3はPWMと共用です。デモ中はこれらの端子の別用途・外部ドライバを停止してください。GPIO 25に相当するPC9は標準コンソールローダーの許可リスト外のため使用しません。GPIO所有権を確保できなければコマンドはエラーを返します。[XousのDabao予約ピン](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md) · [コンソールローダー](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/apps-dabao/dabao-console/src/cmds/bio.rs)

### 専門IC

通常CLIは、F1の8ビットカウンタ、F2の8ビット保持、F1→F2の8ビットバス、2個のエッジと共通のHighクリアを抽出します。3 IC候補は、入力をリセットで初期化し、個々のイベントの整定後に観測する条件付きの全体構成です。プロジェクトで時間等価を要求した場合は部分一致となり、サイクル等価を要求した場合はこの構成を全体候補から外します。

| 部品 | 個数 | 役割 | 電源・制御ピン |
|---|---:|---|---|
| U1 SN74HC393N（N、PDIP-14） | 1 | 4ビット立下りカウンタ2回路を直列接続 | 14=3.3 V、7=GND、1=COUNT、2と12=RESET、6→13 |
| U2 SN74HC273N（N、PDIP-20） | 1 | 8ビット立上りレジスタ | 20=3.3 V、10=GND、11=CAPTURE、1=U3.2 |
| U3 SN74HC04N（N、PDIP-14） | 1 | クリア極性の反転 | 14=3.3 V、7=GND、1=RESET、2→U2.1。未使用入力3/5/9/11/13はGND、出力4/6/8/10/12は開放 |

| ビット | U1 Q → U2 D | U2 Q → LED |
|---:|---|---|
| 0 | 3 → 3 | 2 → D0 |
| 1 | 4 → 4 | 5 → D1 |
| 2 | 5 → 7 | 6 → D2 |
| 3 | 6 → 8（U1.13にも分岐） | 9 → D3 |
| 4 | 11 → 13 | 12 → D4 |
| 5 | 10 → 14 | 15 → D5 |
| 6 | 9 → 17 | 16 → D6 |
| 7 | 8 → 18 | 19 → D7 |

各ICのVCC–GND直近に100 nFを1個ずつ置きます。入力の既定レベル用に10 kΩを3本用い、COUNTは3.3 V、CAPTUREとRESETはGNDに接続します。表示には低電流LED 8個と各2.2 kΩを用い、各Qから抵抗・LEDを経てGNDへ接続します。BIO出力にも表示する場合は別の抵抗・LED組を使用します。電源安定後にホストからRESETを印加します。[U1 データシート](https://www.ti.com/lit/ds/symlink/sn74hc393.pdf) · [U2 データシート](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf) · [U3 データシート](https://www.ti.com/lit/ds/symlink/sn74hc04.pdf)

### ULX3S

対象はULX3S v3.0.8/v3.1.8のECP5-85K、CABGA381です。J1の1番は角パッドです。J1-4をDabao 33番と共通GNDにします。3入力は上表のJ1へ接続します。RESETは独立した外部入力です。D0～D7はオンボードLEDで、FPGA端子は順にB2、C2、C1、D2、D1、E2、E1、H3です。[ピン制約](fpga/pins.lpf)

FTDI側USBに接続して、揮発性のSRAMに書き込みます。

```sh
openFPGALoader -b ulx3s --detect
openFPGALoader -b ulx3s -m examples/counter_capture_8bit/fpga/top.bit
```

[機能RTL](fpga/core.sv)はBIOの状態更新式から既存のRust生成器が出力したものです。[ボードラッパー](fpga/top.sv)は25 MHz入力、2段同期、1,250分周のサンプルイネーブル、起動時の初期化とLED端子を接続します。機能RTLは既存の公開段を持ち、前回サンプルの結果を次のイネーブルで端子に出します。ビットストリーム再生成時の合成ログ、配置配線ログ、詳細タイミングは出力先の `synthesis.log`、`route.log`、`route.json` に残ります。[公開した配置配線結果](fpga/route.json)

## dabao-consoleの準備

XousとDabaoを既にビルドできるWindows環境で、以下をbio2rtlのルートからPowerShellで実行します。元のXous作業コピーは既存の実験コマンドや未コミットのファイルを含むので、新規の作業ディレクトリにコピーしてから変更します。使用したXousの基点は `3fb952f0f81d83ed8dd44f57a6a68ec42f298578` です。標準の独立クローンにも同じインストーラを適用できます。[Xousのビルド・書き込み手順](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md)

```powershell
$demo = (Resolve-Path examples/counter_capture_8bit).Path
$src = Read-Host '既存のxous-coreチェックアウトの絶対パス'
$dst = Join-Path $env:TEMP ("counter-xous-" + [guid]::NewGuid())
robocopy $src $dst /E /XD target /NFL /NDL /NJH /NJS /NP
if ($LASTEXITCODE -ge 8) { throw 'Xous copy failed' }
python "$demo/console/install.py" $dst
if ($LASTEXITCODE) { throw 'Counter install failed' }
Set-Location $dst
cargo xtask dabao dabao-console
if ($LASTEXITCODE) { throw 'Xous build failed' }
Get-Item target/riscv32imac-unknown-xous-elf/release/apps.uf2
```

[インストーラ](console/install.py)は `apps-dabao/dabao-console/src/cmds/test.rs` にサブコマンドを追加し、[信号発生・RAMロード処理](console/counter.rs)と `program.bin` を同じディレクトリに置きます。既存の別内容の同名ファイルがあれば停止します。`apps.uf2` はアプリ領域全体の更新です。他のDabaoアプリも使用している場合は、その全アプリを従来どおりxtaskのビルド対象に含め、復元用の元のアプリイメージを保管してください。

1. 既存のloader・kernelと同じリビジョン／設定のapps.uf2を用意します。環境が一致しない場合は元のボードの構成を確認するか、デモ専用ボードを使用します。
2. USBに接続する間、DabaoのPROGを押し続けてboot1を起動し、`BAOCHIP` ボリュームを確認します。先ほどの `apps.uf2` をそのルートにコピーし、書き込み完了・安全な取り外しを待ってPROGを押します。
3. 実行モードのシリアルポートを選び、例えばWindowsでは `bio-loader --port COM7 --console`、Linuxでは `bio-loader --port /dev/ttyACM0 --console` で接続します。番号は接続中のボードに合わせます。[bio-loader](https://github.com/baochip/bio-loader)
4. `test counter init` でホスト出力だけを初期化します。BIOも比較するときは続けて `test counter load` を実行します。これは空きコア1個と指定の11パッドを確保し、そのコアのRAMへ160バイトをロードして起動します。以前の保存済みBIOと別の資源を使います。コンソールにはコアと設定結果が `actual Quantum Some(20000) Hz` の形式で表示されます。競合時は使用中の実験を確認し、空き資源を確保してください。
5. 配線と電源を確認し `test counter demo` を実行します。各段階の表示は約1.2秒です。端末に出る数値は期待値です。実際のDATAは各ターゲットのLEDまたは高インピーダンス入力で確認します。

| 操作 | 完了時のDATA（16進） |
|---|---|
| RESET | 00 |
| COUNTを6回 | 00 |
| CAPTURE | 06 |
| COUNTを3回 | 06 |
| CAPTURE | 09 |
| RESET | 00 |

個別操作は `test counter count 6`、`test counter capture`、`test counter reset` です。countは符号なし32ビット整数を受け付け、指定回数を出力した後にプロンプトへ戻ります。所要時間は1回あたり約20 ms以上です。周回はリセット後に255回数えて保存し、FFを確認し、もう1回数えて保存し00を確認します。保存を2回続けた場合の表示も一致することを確認します。FPGAや専門ICだけを試すときには `test counter init` と刺激コマンドを使えます。BIOのRAMロードは不要です。

## 比較試験と適用範囲

初期設定ではHigh・Lowを各10 ms以上保持します。BIOとFPGAの目標サンプリングは20 ksample/s（周期50 µs）で、1レベル当たり約200サンプルあります。Dabaoの実際のQuantumをloadの表示で確認してください。共通試験ではRESET解除の前後でCOUNT/CAPTUREを安定させ、異なる端子のイベントを10 ms以上離し、出力の整定後に観測します。

専門ICのCOUNTは非同期リップルカウンタを駆動します。COUNTからCAPTUREまでに下位桁と上位桁の伝搬、273のセットアップ、配線と負荷の余裕が必要です。このHC構成の3.3 Vでの最大動作周波数は未確定です。保持時間、クリアの解除条件、入力パルス幅も適用されます。非常に短いパルスはBIO/FPGAではサンプルされないことがあります。COUNTとCAPTUREを重ねると、BIOの「加算後を保存」と専門ICの動作は一致しない場合があります。RESETも専門ICでは非同期です。[U1のスイッチング特性](https://www.ti.com/lit/ds/symlink/sn74hc393.pdf) · [U2のタイミング要件](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf)

[共通試験列](sequence.csv)の行はCOUNT、CAPTURE、RESETと期待DATA（10進）です。全574行を未変更の公式APB BIOシミュレータ、生成RTLと実際のボードラッパー、選定JSONの番号付き端子を結線した[独立ICモデル](ic_models.sv)で再生しました。D0～D7がそれぞれ単独で点灯する8値を含みます。公式APBでは5.12 MHz/Q=256と350 MHz/Q=17500の両方で同じ全行を照合しました。高速化したデジタル試験では1行を200 µs保持します。専用ICモデルは理想論理です。FPGAの配置配線タイミング、機能のサンプル単位のSAT証明、3方式の有限入力列での一致、実機測定は個別の結果です。負例としてU2のD0とD1（3番と4番）を入れ替えると、最初のCAPTUREで期待06に対しIC側だけ05となり、試験が失敗しました。今回のDabao、ULX3S、専門IC実機はすべて **NOT_TESTED** です。

```sh
# 上記のビルドに加え、Verilator・Icarus Verilog・Yosysを用意する
make -C "$BIO_SIM" build
python3 "$D/check.py" build/counter-demo/ulx3s "$BIO_SIM/build/bio_sim"
cmp "$D/sequence.csv" build/counter-demo/ulx3s/sequence.csv
python3 "$D/check_matching.py" "$BIO2RTL"
yosys -p "read_verilog -sv $D/fpga/core.sv $D/proof.sv; prep -top counter_step_proof -flatten; sat -verify -prove ok 1"
python3 tests/spec/circuits/prove_architecture.py "$(command -v yosys)" build/counter-demo/ulx3s/spec --functional --mutations
```
