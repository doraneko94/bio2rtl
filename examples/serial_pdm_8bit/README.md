# 直列入力型8ビットPDM

[カウンタと共通の環境構築・Dabaoへの書き込み](../../README_ja.md#environment)は初回だけ行います。両デモに同じファームウェアを使います。

Dabaoのホストが8ビットの設定値とTICKを送ります。BIO、ULX3S、市販の専用ICの出力について、256 TICK中にHighとなる回数を比較します。

<a id="pdm-test"></a>

## PDMのBIOを転送する

カウンタの操作中なら `test close` で `Released` を確認し、Tera Termで接続を切ります。USBを抜き、カウンタの配線をすべて外します。PB11とPC11はデモ間で役割が変わります。

**WSLのBash** で [main.c](bio_sim/main.c) からPDMを作ります。

```bash
cd ~/bio-sim/sw
mkdir serial_pdm
cp ~/bio2rtl/examples/serial_pdm_8bit/bio_sim/main.c serial_pdm/
../.venv/bin/python -m ziglang build -Dmodule=serial_pdm
cp serial_pdm/serial_pdm.bin /mnt/c/bio-demo/
```

USBでDabaoを起動します。Tera Termを切断した状態で **WindowsのPowerShell** から転送します。`COM7` はDabaoのポート名に置き換えます。

```powershell
cd C:\bio-demo
bio-loader --port COM7 --code .\serial_pdm.bin --quantum 50KHz --pads PB1,PB2,PB3,PB11,PB12,PC0
```

`Reload complete` を確認してUSBを抜きます。

<a id="pins"></a>

## 入力の接続と初期化

電源を切ってから、表のCPU出力とBIO入力をジャンパ線でつなぎます。比較時は同じCPU出力をULX3Sまたは専用ICにも分岐します。各基板は個別に給電し、DabaoのGNDをULX3SのJ1-4またはICのGNDにつなぎます。未給電の基板には信号を送りません。[Dabao端子図](https://baochip.github.io/dabao/pinout/) · [ULX3S制約](fpga/pins.lpf)

| 信号 | DabaoのCPU出力 | DabaoのBIO入力 | ULX3S端子 / FPGA | 専用ICの入力 |
|---|---|---|---|---|
| DATA | PB5 | PB1 | J1-6 / B11 | U1.14 |
| SHIFT_CLK | PC12 | PB2 | J1-8 / A10 | U1.11 |
| LATCH | PB4 | PB3 | J1-7 / A11 | U1.12 |
| RESET_n | PC10 | PB11 | J1-10 / A9 | U4.1、U5.1 |
| TICK | PC11 | PB12 | J1-9 / B10 | U4.11、U5.9 |

PDM_OUTはDabaoの **PC0**、ULX3SのLED0（B2）、専用ICのU5.2で別々に観測します。[専用ICの配線表](wiring.md)と解析レポートでは、PB1、PB2、PB3、PB11、PB12は同じ番号のGPIO、PC0はGPIO16です。

PC11をTICK出力に使うため、同じ端子を使うSDやQSPIを停止してください。[デモ用コンソール](../dabao-console/README.md)

PC0から2.2 kΩの抵抗を経由して低電流LEDのアノードにつなぎ、カソードをGNDにつなぎます。USBをつなぎ直し、**Tera Term** の「新しい接続」で「シリアル」を選んでDabaoのCOMポートに接続します。通信設定は `1000000` bps、8ビット、パリティなし、ストップビット1、フロー制御なしです。改行は受信 `AUTO`、送信 `LF` にします。

<a id="pdm-commands"></a>

Tera Termで `bio reload` を実行し、`BIO load successful` が表示されたら数秒おきに1行ずつ実行します。

```text
test serialpdm level 0
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
test close
```

`Released` を確認してからTera Termで接続を切ります。試験中に `test serialpdm reset` を実行すると、累積誤差と出力をクリアし、動作中のTICKを現在の設定値で再開します。

### 波形を確認する

最初の `test serialpdm level` では、電源が安定してからRESET_nをLowに保ち、上位ビットから順に8ビットを送ります。LATCHで値を確定し、リセットを解除してからTICKを開始します。HC595の確定段の電源投入値は未定です。設定変更・リセット時の要求はTICKがLowに戻ったところで処理し、動作中であれば次の周期から再開します。1 kHzを目標に半周期500 µsの待ちを校正します。スケジューリングやIOXアクセスが待ち時間を延ばすため、実際の周波数は要測定です。DabaoのBIOは50 kHz（周期20 µs）で入力を取得し、TICKのHigh・Low各500 µsはそれぞれ25周期に相当します。セットアップ・ホールド、クロック許容差を含む余裕が必要です。TICKの途中で受信することはできますが、DIPの保証範囲はLATCHとTICKの分離、およびTICK前の加算結果の整定を含みます。

LEVELが0、64、128、192、255のとき、256 TICK中のHigh数はそれぞれ0、64、128、192、255です。実時間の平均点灯率は周期が均一な場合に0、25、50、75、99.61%になります。LEVEL=1、TICK=1 kHzでは1パルスの間隔は256 msです。知覚される明るさと周期のジッタは実機で確認してください。

## FPGAと市販ICで比較する場合

[ULX3S用のtop.sv](fpga/top.sv) は同期回路と分周器を含む `sampled_loop` を接続します。カウンタの手順で `deploy` が生成する `bio_sampled` とは端子が異なります。ボード用の回路を再現する場合は、[同梱アセンブリ版の時間検証と合成](../../docs/REBUILD_ja.md#rebuild)を使います。C版の時間等価性は未検証です。

## 実機部品と比較範囲

| 実装部品 | 数量 | 機能 |
|---|---:|---|
| TC74HC595AP(F) | 1 | 受信シフトと独立した確定段 |
| CD74HC283E | 2 | 下位4ビットのC4を上位4ビットのC0へ接続 |
| SN74HC273N | 1 | 8ビットの加算結果を帰還 |
| TC74HC175AP(F) | 1 | 上位キャリーをTICKで保持 |
| 100 nFセラミック | 5 | 各DIPの電源端子直近をバイパス |
| 10 kΩ | 5 | DATA、SHIFT、LATCH、TICK、RESET_nをGNDへ弱くプルダウン |
| 低電流LED、2.2 kΩ | 各1 | 各ターゲットの独立出力から抵抗、LED、GNDへ |

ICは3.3 Vで使用します。表のNCは出力の開放、GND・3V3は接続を意味します。TC74HC175APの10番は3Q出力でNCです。10番をGNDへ接続すると出力を短絡する可能性があります。SN74HC595NとSN74HC175Nが標準選定で、掲載配線は同じ制御極性・エッジ・DIP端子配置を確認した購入済み東芝品を使います。HC165は並列入力型です。PWMのデューティ設定は等しい平均値を許しても各TICKのビット列を決めるこの帰還式を実装しません。配線の成立条件は定格電源、入力の安定、2段の桁上がりを含む整定です。使用部品の3.3 V条件で保証できる回路全体の最大速度はUNKNOWNです。[全DIP端子・メーカー資料](wiring.md) · [選定結果](report/report.html) · [東芝TC74HC175AP](https://toshiba.semicon-storage.com/info/docget.jsp?did=12022&prodName=TC74HC175AP)

Dabaoの出力負荷は2.2 kΩあたり3.3 Vで最大1.5 mAです。LEDの順方向電圧分だけ実際には減少します。GPIOの駆動強度は設定可能ですが、使用基板の同時出力時の許容総電流・実測電流は未確認です。[Baochip電気仕様・I/Oバンク](https://github.com/baochip/baochip-1x/blob/main/docs/src/ch01-00-electrical-specifications.md)

## BIOの動作と検証結果

受信中に設定値を変えず、LATCH後も累積誤差を引き継ぎます。各TICK立上りで、旧誤差と確定済みLEVELの和から下位8ビットを帰還し、桁上がりをPDM_OUTに保持します。RESET_nがLowの間は誤差と出力をクリアします。BIOで同じサンプルに複数の立上りがある場合、TICKは旧LEVEL、LATCHは旧受信値、SHIFTは現在のDATAを使用します。専用ICと比較する場合は各信号の変化を時間的に離します。[BIO](program.S) · [別実装](alternative.S) · [独立参照と刺激](reference.py)

標準版と別実装の両方で、配線表に従ったICモデルと生成RTLの出力を独立した参照モデルと照合しました。標準起動手順の時間等価証明は25 MHz・Q=512・スナップ有効でL1～L3 PASSです。通常のbio-loaderのライブGPIOは別のAPB試験で比較しました。L4はUNKNOWN、Dabao・ULX3S・購入ICはNOT_TESTEDです。[DIP試験](program-pins.json) · [時間証明](asic/time-proof.json) · [回路図](asic/xschem/serial_pdm_8bit_core.sch)
