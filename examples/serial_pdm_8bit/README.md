# 直列入力型8ビットPDM

[Dabaoの準備](../../README_ja.md#dabao) · [PDMの操作](../../README_ja.md#demo-2-serial-input-pulse-density-modulator) · [FPGA](../../README_ja.md#demo-fpga) · [専用IC](../../README_ja.md#demo-ic) · [TR-1um](../../README_ja.md#demo-asic) · [再生成](../../docs/REBUILD_ja.md#files)

比較には8ビットの設定を直列送信し、リセットとTICKを独立に制御できる信号源が必要です。期待値は256 TICK中のHigh数で確認します。

<a id="pins"></a>

## 入力の接続と初期化

表は信号源から見た各ターゲットの入力端子です。汎用コンソールに波形生成コマンドはありません。分岐配線は電源を切ってから行います。各基板は個別に給電し、DabaoのGNDをULX3SのJ1-4またはICのGNDにつなぎます。未給電の基板には信号を送りません。[Dabao端子図](https://baochip.github.io/dabao/pinout/) · [ULX3S制約](fpga/pins.lpf)

| 信号 | DabaoのBIO入力 | ULX3S端子 / FPGA | 専用ICの入力 |
|---|---|---|---|
| DATA | PB1 | J1-6 / B11 | U1.14 |
| SHIFT_CLK | PB2 | J1-8 / A10 | U1.11 |
| LATCH | PB3 | J1-7 / A11 | U1.12 |
| RESET_n | PB11 | J1-10 / A9 | U4.1、U5.1 |
| TICK | PB12 | J1-9 / B10 | U4.11、U5.9 |

PDM_OUTはDabaoの **PC0**、ULX3SのLED0（B2）、専用ICのU5.2で別々に観測します。[専用ICの配線表](wiring.md)と解析レポートでは、PB1、PB2、PB3、PB11、PB12は同じ番号のGPIO、PC0はGPIO16です。

TICKはBIOのPB12に入力します。[デモ用コンソール](../dabao-console/README.md)

[PDMの操作](../../README_ja.md#pdm-test)では、電源が安定してからRESET_nをLowに保ち、上位ビットから順に8ビットを送ります。LATCHで値を確定し、リセットを解除してからTICKを開始します。HC595の確定段の電源投入値は未定です。信号源は設定変更・リセット時にTICKをLowに保ちます。例えば1 kHzの対称クロックでは半周期は500 µsです。実際の信号源と周波数は未確定です。DabaoのBIOは50 kHz（周期20 µs）で入力を取得し、TICKのHigh・Low各500 µsはそれぞれ25周期に相当します。セットアップ・ホールド、クロック許容差を含む余裕が必要です。TICKの途中で受信することはできますが、DIPの保証範囲はLATCHとTICKの分離、およびTICK前の加算結果の整定を含みます。

LEVELが0、64、128、192、255のとき、256 TICK中のHigh数はそれぞれ0、64、128、192、255です。実時間の平均点灯率は周期が均一な場合に0、25、50、75、99.61%になります。LEVEL=1、TICK=1 kHzでは1パルスの間隔は256 msです。知覚される明るさと周期のジッタは実機で確認してください。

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
