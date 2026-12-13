# 直列入力型8ビットPDM

このディレクトリで `bio2rtl spec serial_pdm.dis` と `bio2rtl deploy serial_pdm.dis` を実行すると、`build/serial_pdm/spec/report.html` と `build/serial_pdm/deploy/core.sv` が生成されます。`program.dis` と機械語は同一です。時間等価の検証には `-c project.toml` と独立した証跡を指定します（25 MHz、分周数 512）。ULX3Sでは時間等価版のコアを使います。

[実行環境の選び方](../../README_ja.md#environment) · [Windowsで実機を試す](../../README_ja.md#dabao) · [WSLで回路を再生成する](../../README_ja.md#rebuild)

受信中に設定値を変えず、LATCH後も累積誤差を引き継ぎます。各TICK立上りで、旧誤差と確定済みLEVELの和から下位8ビットを帰還し、桁上がりをPDM_OUTに保持します。RESET_nがLowの間は誤差と出力をクリアします。BIOで同じサンプルに複数の立上りがある場合、TICKは旧LEVEL、LATCHは旧受信値、SHIFTは現在のDATAを使用します。DIP間で比較する際は各エッジを離します。[BIO](program.S) · [別実装](alternative.S) · [独立参照と刺激](reference.py) · [工程別の実行コマンド](../../README_ja.md#demo-2-serial-input-pulse-density-modulator)

## 入力の接続と初期化

表のホスト出力をジャンパで各ターゲットの入力へ分岐します。電源を切って配線し、各基板の電源は分離、GNDはDabao 33・ULX3S J1-4・ICのGNDで共通化します。未給電ターゲットへ信号を印加せず、出力同士は個別のLEDへ接続します。ULX3Sは85K、J1の角パッドが1番です。GPIO番号はPBを0から、PCを16から数えます。[Dabao公式ピン表](https://baochip.github.io/dabao/pinout/) · [ULX3S制約](fpga/pins.lpf)

| 信号 | Dabaoホスト 物理/ポート | BIO 物理/ポート/番号 | ULX3S J1/FPGA | DIPの接続先 |
|---|---|---|---|---|
| DATA | 35 / PB5 | 29 / PB1 / 1 | 6 / B11 | U1.14 |
| SHIFT_CLK | 2 / PC12 | 31 / PB2 / 2 | 8 / A10 | U1.11 |
| LATCH | 34 / PB4 | 32 / PB3 / 3 | 7 / A11 | U1.12 |
| RESET_n | 5 / PC10 | 27 / PB11 / 11 | 10 / A9 | U4.1、U5.1 |
| TICK | 4 / PC11 | 26 / PB12 / 12 | 9 / B10 | U4.11、U5.9 |
| PDM_OUT | — | 14 / PC0 / 16 | LED0 / B2 | U5.2 |

PC11にはSDCLKとQSPIの経路があります。確認したピン表・Xous HALにはこの配線に使えるPWM出力、またはサブミリ秒周期でGPIOを駆動できるコールバックの裏付けがありません。ホスト5パッドを一括予約する独立ワーカースレッドでTICKを生成します。PC13のUSB制御は使いません。SD・QSPIや他のプログラムが使用中なら予約エラーを確認してください。[Xous置換ファイル、ビルド・復元](dabao-console/README.md)

**WindowsのPowerShell**　[Windows側の準備](../../docs/SETUP.md#windows)を済ませ、[PDM用のコンソール](dabao-console/README.md)をビルドしてDabaoに書き込みます。[bio-loaderを導入してCOMポートを確認](../../README_ja.md#bio-loader)し、[PDMの転送・配線・接続手順](../../README_ja.md#demo-2-serial-input-pulse-density-modulator)に従います。同梱の `program.bin` を使う場合はWSLでの再生成は不要です。

**Dabaoのコンソール**　`Console ready` が表示されたら、以下を1行ずつ入力します。

```text
test serialpdm init
test serialpdm level 0
test serialpdm reset
test serialpdm start
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
test serialpdm stop
test serialpdm close
```

電源安定後、RESET_nをLowに保持して8ビットをMSBからSHIFTし、LATCH、リセット解除の順に実行してからTICKを開始します。HC595の確定段の電源投入値は未定です。設定変更・リセット時の要求はTICKがLowに戻ったところで処理し、動作中であれば次の周期から再開します。1 kHzを目標に半周期500 µsの待ちを校正します。スケジューリングやIOXアクセスが待ち時間を延ばすため、実際の周波数は要測定です。DabaoのBIOは50 kHz（周期20 µs）で入力を取得し、TICKのHigh・Low各500 µsはそれぞれ25周期に相当します。セットアップ・ホールド、クロック許容差を含む余裕が必要です。TICKの途中で受信することはできますが、DIPの保証範囲はLATCHとTICKの分離、およびTICK前の加算結果の整定を含みます。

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

両デモを同時に組む場合、393は1/3個、273は2/3個、04は1/3個、283は2/4個、175は1/3個、595は1/2個を使用します。2つのDabaoファームウェアとGPIO割り当ては各試験で切り替えてください。Dabaoの出力負荷は2.2 kΩあたり3.3 Vで最大1.5 mA、8灯合計の計算上限は12 mAです。LEDの順方向電圧分だけ実際には減少します。GPIOの駆動強度は設定可能ですが、使用基板の同時出力時の許容総電流・実測電流は未確認です。[Baochip電気仕様・I/Oバンク](https://github.com/baochip/baochip-1x/blob/main/docs/src/ch01-00-electrical-specifications.md)

両機械語で番号付きDIPと生成RTLを独立参照に照合しました。標準起動手順の時間等価証明は25 MHz・Q=512・スナップ有効でL1～L3 PASSです。通常のbio-loaderのライブGPIOは別のAPB試験で比較しました。L4はUNKNOWN、Dabao・ULX3S・購入ICはNOT_TESTEDです。[DIP試験](program-pins.json) · [時間証明](asic/time-proof.json) · [回路図](asic/xschem/serial_pdm_8bit_core.sch)
