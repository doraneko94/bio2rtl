# ULX3S用の2つの回路を生成して検査する

[English](FPGA_REPRODUCTION.md)

同梱のClock Divider（4分周器）とI²C GPIO Expanderの機械語から、ULX3S 85K（Lattice ECP5 LFE5U-85F-6BG381C）に書き込めるビットストリームを生成します。両回路とも合成と配置配線に成功しています。分周器は所有者がDabaoを信号源として実機動作を確認しました。エキスパンダの実機検査は **NOT_TESTED（未実施）** です。

## 1. ビルドツールを用意する

LinuxまたはWSLのBashを使用します。公開ブランチ `submission/hackathon-2026` を取得したディレクトリ、または配布用ソースを展開したディレクトリの直下で実行します。

| ツール | 確認した版と用途 |
|---|---|
| Rust・Cargo | 安定版1.100.1。同梱のCargo.lockを使ってコンパイラをビルドします。[rustup](https://rustup.rs/) |
| Verilator | 5.020。RTLシミュレーションにはC++コンパイラ、Make、Perlも必要です。ライセンスはLGPL-3.0またはArtistic-2.0です。[導入手順](https://verilator.org/guide/latest/install.html) |
| Yosys・nextpnr-ecp5・ecppack | 順に論理合成、配置配線、ビットストリーム生成を行います。下記のYoWASPパッケージにはECP5のデバイスデータが含まれます。同じ環境変数でネイティブ実行ファイルを指定することもできます。YosysとnextpnrのライセンスはISCです。[Yosys](https://github.com/YosysHQ/yosys)・[nextpnr](https://github.com/YosysHQ/nextpnr)・[Trellisデータ](https://github.com/YosysHQ/prjtrellis-db) |
| openFPGALoader | 1.2.0、Apache-2.0。実機に書き込むときはUSB接続するPCに用意します。WindowsのMSYS2 UCRT64でのパッケージ名は `mingw-w64-ucrt-x86_64-openFPGALoader` です。[導入手順](https://trabucayre.github.io/openFPGALoader/guide/install.html) |

RustとVerilatorを用意したら、次を同じシェルで実行します。Python仮想環境は外部のYoWASPツール用です。bio2rtl本体と実機報告の読み込みはRustで動作します。

```bash
cargo build --release --bin bio2rtl --locked
verilator --version
python3 -m venv "${TMPDIR:-/tmp}/bio2rtl-fpga-tools"
source "${TMPDIR:-/tmp}/bio2rtl-fpga-tools/bin/activate"
pip install 'yowasp-yosys==0.71.0.0.post1285' 'yowasp-nextpnr-ecp5==0.11.1.0.post826' 'yowasp-runtime==1.96' 'wasmtime==47.0.1'
export YOSYS=yowasp-yosys NEXTPNR_ECP5=yowasp-nextpnr-ecp5 ECPPACK=yowasp-ecppack
export BIO2RTL_PROOF_YOSYS=yowasp-yosys VERILATOR=verilator
```

## 2. 回路とレポートを生成する

出力先には新しいディレクトリを指定します。スクリプトは各逆アセンブルファイルに収録された機械語と、その隣のプロジェクトTOMLを使います。別途アセンブルした機械語と照合する場合は、個別の `deploy` コマンドに `--firmware program.bin` を渡します。[ビルドスクリプト](../tools/reproduce_fpga.sh)

```bash
tools/reproduce_fpga.sh "$PWD/build/submission" ulx3s-85
```

| `build/submission/` 内の出力先 | 内容 |
|---|---|
| `divider/`、`i2c/` | 機械語 `program.bin`、メーカー非依存の機能RTL `core.sv`、生成結果のレポート |
| `<設計名>/ulx3s-85/` | ボード用ラッパー `top.sv`、端子制約 `pins.lpf`、ビットストリーム `top.bit`、工程結果 `stages.tsv`、タイミング解析 `route.json` |
| `<設計名>/tr1um/` | TR-1umの構造Verilog、Xschem回路図、検証結果 |
| `divider-report/`、`i2c-report/` | 実機記録を取り込んだ `report.json` と、オフラインで開ける `report.html` |

TR-1um向けの出力だけが必要な場合は次のコマンドを使用します。SPICEモデルの利用と製造には別途PDKの取得と利用条件の確認が必要です。コンパイラのライセンスはApache-2.0です。[ライセンス](../LICENSE)・[TR-1um環境](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript)

```bash
target/release/bio2rtl build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/tr-divider
target/release/bio2rtl build examples/i2c_gpio_2bit/i2c-gpio-hw.dis --build-dir build/tr-i2c
```

## 3. DabaoとULX3Sを接続する

一度に検査する回路は1つです。配線を変更するときは両基板の電源を切ります。ULX3S v3.0.8とv3.1.8はいずれもJ1の1番が角形パッド、4番がGNDです。基板裏面の版表示とU1の型番を確認してください。両基板は各自のUSBから給電し、GNDを共通にします。電源線は相互に接続しません。信号ジャンパを開いた状態でULX3SのI/Oバンク電圧とDabaoの信号レベルがともに3.3 Vであることを確認し、異なる場合はレベル変換器を使います。出力の測定には高インピーダンスのプローブを使います。[ULX3S回路図](https://github.com/emard/ulx3s)・[Dabao端子表](https://baochip.github.io/dabao/pinout/)

| 信号 | Dabaoの物理端子 | ULX3Sのコネクタ・FPGA端子 | 接続方法 |
|---|---|---|---|
| GND | 33番 | J1-4 | 共通GND |
| TICKまたはSCL | 分周器は34番（PB4）、I²Cは27番（PB11） | J1-6、B11 | DabaoからFPGAへ入力 |
| OUTまたはSDA | 分周器の出力先はプローブ、I²Cは26番（PB12） | J1-8、A10 | 分周器のOUTは測定器のCH2へ。SDAは双方向のオープンドレイン。 |
| RESET | 外部スイッチ | J1-7、A11 | 10 kΩでGNDに接続し、押すとULX3S側の3.3 Vにつながるようにします。Highでリセットします。分周器はTICK停止中でもリセットでき、エキスパンダにはボードクロックが必要です。 |
| GPIO0、GPIO1 | プローブ | J1-10、A9とJ1-12、B9 | 入力試験時は弱いプルアップ・プルダウンで値を設定します。 |

### Clock Divider

1. 信号ジャンパを開いたままULX3SのFTDI側USBから給電します。85Kデバイスの認識を確認し、使用ファイルのハッシュを記録して、揮発性のSRAMに書き込みます。WSLからWindows版の書込みツールを呼び出す場合は `wslpath -w` でビットストリームのパスを変換してください。

   ```bash
   openFPGALoader -b ulx3s --detect
   sha256sum build/submission/{divider,i2c}/ulx3s-85/top.bit
   openFPGALoader -b ulx3s -m build/submission/divider/ulx3s-85/top.bit
   ```

2. Dabaoにはテストクロック用コマンドを備えたファームウェアを使います。`bio-loader --port PORT --console` の `PORT` を実際の実行モードのポート名に置き換えて接続します。`test clock stop` で停止し、信号ジャンパをつないでRESETを押して離してから、`test clock start` を実行します。
3. PB4とOUTを同時に測ります。入力16周期に対して出力4周期になることを確認します。入力実測が2 Hzなら出力の期待値は0.5 Hz、定常時のデューティ比は50%です。クロックを止めてOUTの保持を確認し、再開した後、停止・リセットして再試験できます。終了時は `test clock stop` を実行します。所有者による報告は機能動作の確認で、周波数の実測値・波形・書き込んだファイルの識別情報は未報告です。

### I²C GPIO Expander

両基板の電源を切って配線を変更し、DabaoのローカルBIOスレーブにつながるSCL・SDAのジャンパを両方外します。SCL・SDAをそれぞれ3.3 Vへプルアップします。短い配線では4.7 kΩを目安とし、既設の抵抗と実際の立上がり時間を確認してください。バスの信号ジャンパを開いたまま給電してSRAMに書き込み、バスを接続してリセットします。

```bash
openFPGALoader -b ulx3s -m build/submission/i2c/ulx3s-85/top.bit
```

既存のBaoProbeエキスパンダ検査アプリを使います。このファームウェアと分周器用のテストクロックファームウェアは別途用意します。既存のBaoProbeプロジェクトからアプリをロードする場合、ブートローダーモードでの `baoprobe run --no-monitor` はDabaoのファームウェアを上書きすることがあります。`baoprobe ports` で実行モードのポート名を確認し、`bio-loader --port PORT --console` で接続します。[BaoProbe](https://github.com/J-IMPACT/baoprobe)・[bio-loader](https://github.com/baochip/bio-loader)

| コンソールでの操作 | 期待値 |
|---|---|
| `id` | デバイスIDは0x20 |
| `dir 0`、`out 2`、`out`、`in` | 出力が無負荷ならOUT・INPUTともに0x02 |
| `test` | 出力が0、1、2、3、0の順に変化 |
| `dir 3`、`in` | GPIO0を弱くプルアップ、GPIO1を弱くプルダウンした場合は0x01 |

Xousマスターの設定は400 kHzです。SCLの周波数とバスの立上がり時間を実測し、アドレス0x42、repeated START、スレーブのACK、最後のマスターNACKを波形で確認します。書込み禁止レジスタや異なるアドレスへのアクセスは別途シミュレーションで検査しています。実機判定は **NOT_TESTED** です。

## 4. 証跡を保存・更新する

生成物のディレクトリ、ツールの版、各工程の終了コード、実機記録JSON、波形を一緒に保存します。新しく実測したときは記録をコピーし、観測した値と実際に書き込んだファイルのSHA-256を記入してください。以下は同梱の記録を取り込む例です。回路を再生成せず、新しいディレクトリにJSONとHTMLを出力します。

```bash
target/release/bio2rtl report-hardware build/submission/divider \
  --record tests/deploy/hardware/divider.json -o build/divider-observed
target/release/bio2rtl report-hardware build/submission/i2c \
  --record tests/deploy/hardware/i2c.json -o build/i2c-observed
```

保存済みのBIO参照コミットは `7e9c9615e1c900c7ddae1c4645a87078b217abc3` です。開発用の証明には、それぞれ指定されたRTLとツールが必要です。Git作業ツリーからコンパイラ、デモ、公開レポートをアーカイブするには `tools/package_hackathon_source.sh HEAD bio2rtl-submission-source.tar.gz` を実行します。[検証ワークフロー](../.github/workflows)・[BIO参照実装](https://github.com/baochip/bio-sim)
