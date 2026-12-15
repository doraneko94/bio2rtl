# 直列入力型8ビットPDM

[カウンタと共通の環境構築・Dabaoへの書き込み](../../README_ja.md#environment)は初回だけ行います。両デモに同じファームウェアを使います。

DabaoのメインCPUから8ビットの設定値とTICKを送り、LEDの明るさを変えます。外付けLED 1個と2.2 kΩ抵抗を、BIO、ULX3S、専用ICの順につなぎ替えます。

<a id="pdm-test"></a>

## 1. DabaoのBIOでLEDを調光する

カウンタの操作中なら `test close` で `Released` を確認し、Tera Termを切断します。外部の回路につないだ試験信号を外してから電源を切り、カウンタの配線をすべて外します。PB11、PC10、PC11はデモ間で役割が変わります。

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

### 試験信号とLEDをつなぐ

最初は電源を切ったDabao上で、各行のCPU出力と **BIO入力** をジャンパ線でつなぎます。後の手順では、CPU出力の接続先をULX3S、専用ICの順に変えます。同時に接続するのは1回路だけです。

| 信号 | DabaoのCPU出力 | DabaoのBIO入力 | ULX3S端子 / FPGA | 専用ICの入力 |
|---|---|---|---|---|
| DATA | PB5 | PB1 | J1-6 / B11 | U1.14 |
| SHIFT_CLK | PC12 | PB2 | J1-8 / A10 | U1.11 |
| LATCH | PB4 | PB3 | J1-7 / A11 | U1.12 |
| RESET_n | PC10 | PB11 | J1-10 / A9 | U4.1、U5.1 |
| TICK | PC11 | PB12 | J1-9 / B10 | U4.11、U5.9 |

[専用ICの配線表](wiring.md)と解析レポートでは、PB1、PB2、PB3、PB11、PB12は同じ番号のGPIO、PC0はGPIO16です。PDM_OUT（GPIO16）は、BIOでは **PC0**、ULX3Sでは **J1-11（GN3、C10）**、専用ICでは **U5の2番** に対応します。

PC11をTICK出力に使うため、同じ端子を使うSDやQSPIを停止してください。[デモ用コンソール](../dabao-console/README.md)

PC0から2.2 kΩの抵抗を経由して低電流LEDのアノードにつなぎ、カソードをGNDにつなぎます。

USBをつなぎ直し、**Tera Term** の「新しい接続」で「シリアル」を選んでDabaoのCOMポートに接続します。通信設定は `1000000` bps、8ビット、パリティなし、ストップビット1、フロー制御なしです。改行は受信 `AUTO`、送信 `LF` にします。

<a id="pdm-commands"></a>

### 3つの回路で共通の調光操作

BIOで試すときだけ、Tera Termで `bio reload` を実行し、`BIO load successful` を確認します。次のコマンドを数秒おきに1行ずつ実行します。LEDが消灯状態から段階的に明るくなり、最後に消えるかを確かめます。

```text
test serialpdm level 0
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
```

最後の `level 0` の後、**1 TICK以上待ってから**次を実行します。設定値を0にする前にTICKを止めると、出力がHighのまま残る場合があります。

```text
test close
```

`Released` を確認します。FPGAや専用ICで試すときの操作はここまでです。

### BIOを停止する

最初のBIO試験を終えたら、同じTera Termで次を実行します。

```text
bio clear
```

`CLEAR` を確認し、Tera Termを切断してUSBを抜きます。CPU出力とBIO入力を結ぶジャンパ線5本を外します。以降はBIOの再転送や再ロードをせず、同じファームウェアで試験信号だけを送ります。

### 波形を確認する場合

最初の `test serialpdm level` では、電源が安定してからRESET_nをLowに保ち、上位ビットから順に8ビットを送ります。LATCHで値を確定し、リセットを解除してからTICKを開始します。HC595の確定段の電源投入値は未定です。設定変更・リセット時の要求はTICKがLowに戻ったところで処理し、動作中であれば次の周期から再開します。1 kHzを目標に半周期500 µsの待ちを校正します。スケジューリングやIOXアクセスが待ち時間を延ばすため、実際の周波数は要測定です。DabaoのBIOは50 kHz（周期20 µs）で入力を取得し、TICKのHigh・Low各500 µsはそれぞれ25周期に相当します。セットアップ・ホールド、クロック許容差を含む余裕が必要です。TICKの途中で受信することはできますが、DIPの保証範囲はLATCHとTICKの分離、およびTICK前の加算結果の整定を含みます。

LEVELが0、64、128、192、255のとき、256 TICK中のHigh数はそれぞれ0、64、128、192、255です。実時間の平均点灯率は周期が均一な場合に0、25、50、75、99.61%になります。LEVEL=1、TICK=1 kHzでは1パルスの間隔は256 msです。知覚される明るさと周期のジッタは実機で確認してください。

## 2. ULX3Sに移して同じLEDを調光する

[カウンタの手順3](../../README_ja.md#demo-fpga)で使うLinux版とWindows版のOSS CAD Suiteを準備します。**WSLのBash** で、手順1の `serial_pdm.dis` と転送した機械語を照合して回路を生成します。

```bash
cd ~/bio-sim/sw/serial_pdm
cp ~/bio2rtl/examples/serial_pdm_8bit/project.toml .
cp ~/bio2rtl/examples/serial_pdm_8bit/fpga/pins.lpf .
bio2rtl deploy serial_pdm.dis -c project.toml --firmware serial_pdm.bin
```

[project.toml](project.toml) は入力5本と `led = 16` を指定します。`core.sv` のトップモジュール `serial_pdm` が入力を2段で同期し、25 MHzを500分周して50 kHzで読み取ります。[pins.lpf](fpga/pins.lpf) は出力 `led` をC10に割り当てます。

同じBashで合成・配置配線します。

```bash
(
  set -e
  export PATH="$HOME/oss-cad-suite/bin:$PATH"
  cd ~/bio-sim/sw/serial_pdm
  mkdir -p build/serial_pdm/ulx3s
  cp build/serial_pdm/deploy/core.sv pins.lpf build/serial_pdm/ulx3s/
  cd build/serial_pdm/ulx3s
  yosys -p 'read_verilog -sv core.sv; synth_ecp5 -top serial_pdm -json synth.json'
  nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 \
    --json synth.json --lpf pins.lpf --textcfg serial_pdm.config --report route.json --write routed.json
  ecppack --compress serial_pdm.config serial_pdm.bit
  cp serial_pdm.bit /mnt/c/bio-demo/
)
```

両基板の電源を切り、PC0から外した抵抗側の線を **J1-11（GN3）** に移します。LEDのカソード、J1-4、DabaoのGNDをつなぎます。J1の番号はPCBのパッド番号です。四角いパッドが1番で、直立オスヘッダーでは奇数と偶数が入れ替わります。Bank 0は3.3 V設定（RV3接続、RV2開放）で使います。両基板のプラス電源はつなぎません。

ULX3SのFTDI側USBをPCにつなぎ、**WindowsのPowerShell** で `C:\Tools\oss-cad-suite\start.bat` を実行します。起動したコマンドプロンプトからSRAMに書き込みます。

```bat
openFPGALoader -b ulx3s -m C:\bio-demo\serial_pdm.bit
```

ULX3Sへの給電を続け、DabaoもUSBで起動します。両方に給電した状態で、手順1の表に従い、CPU出力5本を **ULX3S端子** につなぎます。Tera TermでDabaoに再接続し、`test serialpdm level 0` から調光操作を繰り返します。最後に消灯して `test close` の `Released` を確認し、試験信号5本を外してから両方の電源を切ります。

## 3. 市販IC 5個に移して同じLEDを調光する

ULX3Sを切り離します。**WSLのBash** で次を実行し、`report.html` の **Discrete IC solutions** で5個のICを使う構成を確認します。

```bash
cd ~/bio-sim/sw/serial_pdm
bio2rtl spec serial_pdm.dis
(cd build/serial_pdm/spec && explorer.exe .)
```

電源を切ったまま、[DIPの全端子の配線表](wiring.md)に従って組みます。表の同じ信号名の端子をつなぎ、`NC` は開放します。

| 実装部品 | 数量 | 機能 |
|---|---:|---|
| U1 TC74HC595AP(F) | 1 | 直列データの受信と確定値の保持 |
| U2・U3 CD74HC283E | 2 | 下位4ビットのC4を上位4ビットのC0へ接続 |
| U4 SN74HC273N | 1 | 8ビットの加算結果を帰還 |
| U5 TC74HC175AP(F) | 1 | 上位キャリーをTICKで保持 |
| 100 nFセラミック | 5 | 各ICの電源端子とGNDの間に1個ずつ、ICのすぐ近くに置く |
| 10 kΩ | 5 | DATA、SHIFT_CLK、LATCH、TICK、RESET_nとGNDの間に各1本 |
| 低電流LED、2.2 kΩ | 各1 | J1-11から外した抵抗側の線をU5の2番につなぎ、カソードをGNDにつなぐ |

レポートが挙げるSN74HC595NとSN74HC175Nの代わりに、ここでは端子配置が同じ東芝製のTC74HC595AP(F)とTC74HC175AP(F)を使います。**U5の10番は出力なので開放します。** [TC74HC175APのデータシート](https://toshiba.semicon-storage.com/info/docget.jsp?did=12022&prodName=TC74HC175AP)

DabaoとIC回路のGNDを共通にし、ICに3.3 Vを供給してDabaoを起動します。手順1の表に従い、CPU出力5本を **専用ICの入力** につなぎます。Tera Termで `test serialpdm level 0` から調光操作を繰り返します。消灯して `test close` の `Released` を確認したら、試験信号を外してから電源を切ります。

## 4. TR-1umの回路図を生成する（任意）

カウンタと同じWSLのBashで、FPGAに使った `project.toml` を指定します。

```bash
cd ~/bio-sim/sw/serial_pdm
BIO2RTL_PROOF_YOSYS="$HOME/oss-cad-suite/bin/yosys" \
  bio2rtl build serial_pdm.dis -c project.toml --build-dir build/serial_pdm/tr1um
```

[カウンタの手順5](../../README_ja.md#demo-asic)でPDKを準備したら、次のコマンドで回路図を開きます。

```bash
cd ~/bio-sim/sw/serial_pdm/build/serial_pdm/tr1um/xschem
bash ~/bio2rtl/examples/prepare_demo_xschem.sh .
xschem --rcfile xschemrc.bio2rtl serial_pdm_core.sch
```

## BIOの動作と検証結果

受信中に設定値を変えず、LATCH後も累積誤差を引き継ぎます。各TICK立上りで、旧誤差と確定済みLEVELの和から下位8ビットを帰還し、桁上がりをPDM_OUTに保持します。RESET_nがLowの間は誤差と出力をクリアします。BIOで同じサンプルに複数の立上りがある場合、TICKは旧LEVEL、LATCHは旧受信値、SHIFTは現在のDATAを使用します。専用ICと比較する場合は各信号の変化を時間的に離します。[BIO](program.S) · [別実装](alternative.S) · [独立参照と刺激](reference.py)

C版では公式BIOシミュレータ、生成RTL、合成後の回路、ICモデルで、256設定×256 TICKの出力を独立した参照モデルと照合しました。実演の500分周はサンプル等価です。[検証記録](../../docs/practical/fpga-ports.json)

同梱のアセンブリ版の時間等価性は、[timing.toml](timing.toml) の25 MHz・512分周、スナップ有効でL1～L3がPASS、L4がUNKNOWNです。Dabao、ULX3S、専用ICでの動作、TICK周波数、ジッタ、LEDの明るさは実機未確認です。

Dabaoの出力負荷は2.2 kΩあたり3.3 Vで最大1.5 mAです。LEDの順方向電圧分だけ実際には減少します。GPIOの駆動強度は設定可能ですが、使用基板の同時出力時の許容総電流・実測電流は未確認です。[Baochip電気仕様・I/Oバンク](https://github.com/baochip/baochip-1x/blob/main/docs/src/ch01-00-electrical-specifications.md)
