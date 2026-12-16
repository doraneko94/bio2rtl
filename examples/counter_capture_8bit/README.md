# 8ビットカウンタと表示の保持

[English](README_en.md)

[解説動画](https://www.youtube.com/watch?v=G8dgRv0rvxQ)で、8ビットカウンタの実演をご覧いただけます。[Cソース](bio_sim/main.c)からビルドする手順は[日本語README](../../README_ja.md)にあります。

DabaoのメインCPUでCOUNT、CAPTURE、RESETを生成します。BIOの動作確認後は `test close` で `Released`、続いて `bio clear` で `CLEAR` を確認します。以降はBIOを停止したまま、同じ8個のLEDをULX3S、専用ICの順に移します。

<a id="pins"></a>

## 配線

各行のCPU出力を、試験する回路の入力だけにつなぎます。最初は電源を切ったDabao上でCPU出力とBIO入力をジャンパ線でつなぎます。FPGAへ移るときにこの3本を外します。

LEDの移動と共通GNDの配線は電源を切って行います。FPGAや専用ICを使うときはDabaoと試験対象に個別に給電し、両方に給電してからCPU出力を試験対象につなぎます。電源を切る前に試験信号3本を外します。プラス電源同士や出力同士はつなぎません。[Dabao端子図](https://baochip.github.io/dabao/pinout/) · [ULX3S回路図](https://github.com/emard/ulx3s)

| 信号 | レポート | DabaoのCPU出力 | DabaoのBIO入力 | ULX3S端子 / FPGA | 専用ICの入力 |
|---|---|---|---|---|---|
| COUNT | GPIO1 | PB5 | PB1 | J1-6 / B11 | U1.1 |
| CAPTURE | GPIO2 | PC12 | PB2 | J1-8 / A10 | U2.11 |
| RESET | GPIO3 | PB11 | PB3 | J1-7 / A11 | U1.2、U1.12、U3.1 |

[専用ICの配線表](wiring.md)とレポートのGPIO番号は、BIOプログラムが読み書きする端子を表します。例えば、GPIO1はBIOがCOUNTを読むPB1です。信号を出す側はメインCPUのPB5です。`clear_n` はU3の2番からU2の1番へ送る信号です。

D0が最下位ビットです。各LEDと2.2 kΩ抵抗はつないだまま、抵抗側の線だけを左から右へ移します。

| LED | レポート | ① DabaoのBIO | ② ULX3SのJ1 | FPGA端子 | ③ 専用ICのU2 |
|---|---|---|---|---|---|
| D0 | GPIO16 | PC0 | 11（GN3） | C10 | 2番 |
| D1 | GPIO17 | PC1 | 12（GP3） | B9 | 5番 |
| D2 | GPIO18 | PC2 | 13（GN4） | A8 | 6番 |
| D3 | GPIO19 | PC3 | 14（GP4） | A7 | 9番 |
| D4 | GPIO23 | PC7 | 15（GN5） | B8 | 12番 |
| D5 | GPIO24 | PC8 | 16（GP5） | C8 | 15番 |
| D6 | GPIO26 | PC10 | 17（GN6） | C7 | 16番 |
| D7 | GPIO27 | PC11 | 18（GP6） | C6 | 19番 |

デモ中は同じ端子を使うSD、QSPI、I²Cなどを停止します。[Xousの予約端子](https://github.com/betrusted-io/xous-core/blob/dev/README-baochip.md#reserved-pins-board-designers-take-note) · [固定版のBIOローダー](https://github.com/doraneko94/xous-core/blob/13140b2150d0ebbfe246316aa3c80c115b2e9425/apps-dabao/dabao-console/src/cmds/bio.rs)

### ULX3S

対象はULX3S v3.0.8/v3.1.8のECP5-85K、CABGA381です。基板のJ1-4をDabaoおよびLEDのGNDと共通にします。上の2表の3入力と8出力はすべてBank 0にあります。3.3 V設定（RV3接続、RV2開放）で使用してください。メザニンなど同じ端子を駆動する機器は外します。表はPCBのパッド番号です。角パッドが1番で、メーカー回路図には直立オスヘッダーではコネクタの奇数・偶数番号を読み替える旨の注記があります。基板のGN/GP名で照合してください。

各出力から既存の2.2 kΩ抵抗、LEDのアノード、カソード、GNDの順につなぎます。Highで点灯します。両版のPCBで対象の11信号はそれぞれJ1とU1の2端子にだけ接続されています。公式LPFのGP/GNのコメントはペアを示し、個々の物理パッド番号はコネクタ回路図とPCBで確認できます。[v3.0.8回路図](https://github.com/emard/ulx3s/blob/9908a1f80f4e0daf7cadac7b73228ce745a13d85/gpio.sch) · [LPF](https://github.com/emard/ulx3s/blob/9908a1f80f4e0daf7cadac7b73228ce745a13d85/doc/constraints/ulx3s_v20.lpf) · [PCB](https://github.com/emard/ulx3s/blob/9908a1f80f4e0daf7cadac7b73228ce745a13d85/ulx3s.kicad_pcb) · [v3.1.8回路図](https://github.com/emard/ulx3s/blob/5cfa41fa7fa51ea2de396dafb3b81ff3fe69b0d5/gpio.sch) · [LPF](https://github.com/emard/ulx3s/blob/5cfa41fa7fa51ea2de396dafb3b81ff3fe69b0d5/doc/constraints/ulx3s_v20.lpf) · [PCB](https://github.com/emard/ulx3s/blob/5cfa41fa7fa51ea2de396dafb3b81ff3fe69b0d5/ulx3s.kicad_pcb) · [電源設定](https://github.com/emard/ulx3s/blob/5cfa41fa7fa51ea2de396dafb3b81ff3fe69b0d5/power.sch)

#### ピン配置と入力を読み取る周期

カウンタのC版とアセンブリ版で、次の2ファイルを共用します。

- [project.toml](project.toml) で、入力のCOUNT、CAPTURE、RESETをGPIO1～3に、`led[0]`～`led[7]` を上表の8出力に割り当てます。`deploy` が生成する `core.sv` のトップモジュール `counter` は、起動時に内部状態を初期化し、2段で同期した入力を25 MHzの500周期ごと（20 µs）に読みます。
- [pins.lpf](fpga/pins.lpf) の `LOCATE COMP` で各信号にFPGAの物理端子（`SITE`）を指定します。`IOBUF` で入出力規格、プル抵抗、駆動強度を、`FREQUENCY` でクロック制約を指定します。

例えば最下位のGPIO16は `led[0]` に対応します。次の2行で、J1-11（GN3）につながるC10をD0の出力端子に指定しています。

```text
LOCATE COMP "led[0]" SITE "C10";
IOBUF PORT "led[0]" IO_TYPE=LVCMOS33 PULLMODE=NONE DRIVE=4;
```

#### C版とアセンブリ版のファイル

| 生成元 | 合成に使うカウンタ回路 | 保存済みのビットストリームと配置配線結果 |
|---|---|---|
| [READMEのC版](../../README_ja.md#demo-fpga) | `~/bio-sim/sw/counter/build/counter/deploy/core.sv` | [counter.bit](fpga/from-c/counter.bit) ・ [route.json](fpga/from-c/route.json) |
| [同梱のアセンブリ版](../../docs/REBUILD_ja.md#bitstream) | [fpga/core.sv](fpga/core.sv) | [top.bit](fpga/top.bit) ・ [route.json](fpga/route.json) |

READMEの手順では、C版からその場で生成した `C:\bio-demo\counter.bit` を書き込みます。

### 専用IC

#### RESETとclear_nの配線

レポートの `GPIO3` はRESETです。メインCPUのPB11から、U1の2番と12番、U3の1番に分岐します。U1はHighで2段のカウンタをクリアします。U2のクリア入力はLowで有効なので、U3でRESETを反転します。

**`clear_n` はU3の2番（出力）とU2の1番（入力）だけをつなぎます。** `_n` はLowで有効という意味です。RESETとは別の線で、Dabaoへの接続や追加の抵抗は不要です。

| 状態 | GPIO3＝RESET | U3の出力 `clear_n` | 動作 |
|---|---|---|---|
| 通常時 | Low | High | COUNTの立ち下がりでU1が数え、CAPTUREの立ち上がりでU2が値を記憶する |
| リセット中 | High | Low | CAPTUREを待たずにU1の計数値とU2の表示をともに0にする |

#### 部品とピン番号

F1はU1の8ビットカウンタ、F2はU2の表示用レジスタです。U3はF2のリセットに使います。レポートの `SN74HC04N#1.2` は1個目のSN74HC04Nの2番ピンを指し、この表では `U3.2` と書きます。

| 部品 | 個数 | 役割 | 電源・制御ピン |
|---|---:|---|---|
| U1 SN74HC393N（N、PDIP-14） | 1 | 4ビット立下りカウンタ2回路を直列接続 | 14=3.3 V、7=GND、1=COUNT、2と12=RESET、6→13 |
| U2 SN74HC273N（N、PDIP-20） | 1 | 8ビット立上りレジスタ | 20=3.3 V、10=GND、11=CAPTURE、1=U3.2 |
| U3 SN74HC04N（N、PDIP-14） | 1 | クリア極性の反転 | 14=3.3 V、7=GND、1=RESET、2→U2.1。未使用入力3/5/9/11/13はGND、出力4/6/8/10/12は開放 |

レポートの `count0`～`count7` はU1からU2へのデータ線です。`GPIO16` などは元のBIOでの出力名です。U2の各出力は抵抗を通してLEDだけにつなぎます。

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

各ICのVCC–GND直近に100 nFを1個ずつ置きます。入力の既定レベル用に10 kΩを3本用い、COUNTは3.3 V、CAPTUREとRESETはGNDに接続します。電源安定後にCPU出力を接続し、`test counter reset` を実行します。[U1 データシート](https://www.ti.com/lit/ds/symlink/sn74hc393.pdf) · [U2 データシート](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf) · [U3 データシート](https://www.ti.com/lit/ds/symlink/sn74hc04.pdf)

[カウンタの操作](../../README_ja.md#counter-test)で、最初のRESETから最後のRESETまでの期待値は `00 → 00 → 06 → 06 → 09 → 00` です。2.2 kΩでは3.3 V/2.2 kΩから1灯最大1.5 mA、8灯の合計上限は12 mAです。実際の電流はLEDの順方向電圧に依存します。抵抗値やLEDの個数を変える場合は、端子ごとの駆動電流とボード全体の許容電流を確認してください。[Baochip電気仕様](https://github.com/baochip/baochip-1x/blob/main/docs/src/ch01-00-electrical-specifications.md) · [全端子照合済み配線表](wiring.md)

## BIOの動作

[C版](bio_sim/main.c)と[アセンブリ版](program.S)はQuantum待機の後に3入力を一度に読みます。RESETがHighのサンプルでは計数値と保存値をともに0にし、COUNTとCAPTUREの履歴をその時の入力レベルに更新します。RESETがLowなら、COUNTの立下りで8ビット加算し、CAPTUREの立上りで計数値を保存します。両方が同じサンプルに入った場合は加算後の値を保存します。出力は保存値の8ビットです。初期履歴はCOUNT=1、CAPTURE=0、初期計数値・保存値は0です。ハードウェアの電源投入後には必ずRESETを1回入れてください。

## 比較試験と適用範囲

3個のICで置き換える条件は、最初にRESETを入力し、各操作後に出力が安定してから比較することです。時間等価を要求するとこの構成は部分一致となり、サイクル等価を要求すると回路全体の候補から外れます。

COUNTのHigh・Lowは各10 msです。BIOとFPGAはいずれも50 kHz（周期20 µs）で入力を読むため、10 msは500周期に相当します。RESET解除の前後でCOUNTとCAPTUREを安定させ、異なる端子のイベントを10 ms以上離します。

実演用の [project.toml](project.toml) ではサンプルごとの動作を比較します。同梱のアセンブリ版で入力取得から出力更新までの時間を検証する場合は、25 MHz・1,250分周の [timing.toml](timing.toml) を使います。

専用ICのCOUNTは非同期リップルカウンタを駆動します。COUNTからCAPTUREまでに下位桁と上位桁の伝搬、273のセットアップ、配線と負荷の余裕が必要です。このHC構成の3.3 Vでの最大動作周波数は未確定です。保持時間、クリアの解除条件、入力パルス幅も適用されます。非常に短いパルスはBIO/FPGAではサンプルされないことがあります。COUNTとCAPTUREを重ねると、BIOの「加算後を保存」と専用ICの動作は一致しない場合があります。RESETも専用ICでは非同期です。[U1のスイッチング特性](https://www.ti.com/lit/ds/symlink/sn74hc393.pdf) · [U2のタイミング要件](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf)

[共通試験列](sequence.csv)の574点で、公式BIOシミュレータ、生成RTL、[ICの論理モデル](ic_models.sv)の出力を照合しました。各ビットの単独点灯と、FFから周回しても次のCAPTUREまでFFを保持する動作を含みます。[C版とアセンブリ版の検証記録](../../docs/practical/fpga-ports.json)には両版の合成結果とビットストリームのハッシュがあります。

DabaoのBIO、ULX3S、3個の専用ICを使った回路のいずれでも、計数、CAPTUREによる表示の更新と保持、RESETによる消灯を実機で確認しました。

### カウンタ固有の比較試験を再現する

**WSLのBash** で[再生成ガイドの手順1](../../docs/REBUILD_ja.md#sim)をカウンタで実行し、同じ端末で続けます。`D`、`BIO2RTL`、`BIO_SIM` は手順1の値を使います。[FPGAの合成・配置配線ツール](../../docs/SETUP.md#tools)、Verilator、Icarus Verilog、Yosysが必要です。この試験では `fpga/build.sh` が `counter.dis` と `project.toml` から比較用の回路を生成します。

```bash
bash "$D/fpga/build.sh" build/counter-demo/ulx3s
python3 "$D/check.py" build/counter-demo/ulx3s "$BIO_SIM/build/bio_sim"
cmp "$D/sequence.csv" build/counter-demo/ulx3s/sequence.csv
python3 "$D/check_matching.py" "$BIO2RTL"
yosys -p "read_verilog -sv $D/fpga/core.sv $D/proof.sv; prep -top counter_step_proof -flatten; sat -verify -prove ok 1"
python3 tests/spec/circuits/prove_architecture.py "$(command -v yosys)" build/counter-demo/ulx3s/spec --functional --mutations
```

<a id="check-pins"></a>

#### 配置配線後の12端子を確認する

READMEのC版では、次のコマンドでクロック、3入力、8出力の配置と方向を確認できます。アセンブリ版では `routed.json` のパスを `fpga/build.sh` の出力先か、再生成ガイドの `$OUT/fpga/routed.json` に変更します。`check_pins.py` は標準のピン配置を検査するため、独自の割り当ては不一致となります。

```bash
cd ~/bio-sim/sw/counter
python3 ~/bio2rtl/examples/counter_capture_8bit/fpga/check_pins.py \
  build/counter/ulx3s/routed.json \
  ~/oss-cad-suite/share/trellis/database/ECP5/LFE5U-85F/iodb.json
```

実機で配線順を調べるには、各試験を `test counter reset` で始め、`test counter count N`、`test counter capture` を順に実行します。Nを1、2、4、8、16、32、64、128にすると、対応するLEDだけが点灯するのが期待値です。N=255で全灯したら、さらに1回数えてもFFのまま、次のCAPTUREで00になります。最後に `test close` を実行します。

固定版Xousでの停止・再起動は、使い捨てのソースコピーに[ホスト試験](../../tests/practical/counter_clear.rs)を加えて再現します。bio2rtlのルートから実行してください。

```bash
cargo test --locked --manifest-path tests/practical/Cargo.toml --test console_demo
COUNTER_BIN="$HOME/bio-sim/sw/counter/counter.bin" bash tests/practical/check_upstream.sh "$(mktemp -d)/check"
```

[機能回路図](report/architecture.svg) · [選定レポート HTML](report/report.html) · [JSON・番号付き配線](report/report.json) · [旧版の試験記録](verification.json)
