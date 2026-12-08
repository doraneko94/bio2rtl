# bio2rtl

**Prototype on Baochip, Deploy Anywhere.** bio2rtlはBIO機械語から、メーカー非依存の合成可能なSystemVerilogとTR-1um回路を自動生成します。提出版のFPGA実証ボードはULX3S（Lattice ECP5 85K）です。Clock DividerとI²C GPIO Expanderの両方で配置配線とビットストリーム生成に成功し、分周器は所有者がDabaoを信号源として実機動作を確認しました。エキスパンダの実機はNOT_TESTEDです。[技術文書](docs/FPGA_RELEASE_ja.md)・[両回路の再現手順](docs/FPGA_REPRODUCTION_ja.md)

English: [README.md](README.md)

ファイル構成: [FILE_GUIDE_ja.md](FILE_GUIDE_ja.md) / [English](FILE_GUIDE.md)

bio2rtlは、Baochip BIOの逆アセンブルに含まれる機械語から専用論理回路を生成するコンパイラです。各証明と実機試験が対象とする入力、リセット、時間条件を個別に記録します。

入力はBaochipの `bio-sim` が生成した逆アセンブル（`.dis`）内の機械語と、対応する `bio2rtl.toml` です。同じBIOプログラムから次の出力を作れます。

| 目的 | コマンド | 主な出力 |
|---|---|---|
| FPGAに実装する | `bio2rtl deploy` | 合成可能なSystemVerilog。ULX3S 85Kを指定してFPGAツールを実行するとビットストリームまで生成 |
| TR-1um回路に変換する | `bio2rtl build` | 標準セルの構造VerilogとXschem回路図。`[physical_support]` を有効にするとPOR・I/Oを含む回路図も生成 |
| bio2specで要求仕様を抽出し、半導体候補を比較する | `bio2rtl deploy --requirements …` | 設計から得た仕様、外部から指定した製品要求、候補ごとの判定と根拠をJSON・HTMLで出力 |

## インストール

安定版Rustが使える環境で、リポジトリのルートから次を実行します。インストールしたコマンドにはTR-1umのセル情報、サポート回路図、デモ用Cソースが含まれます。生成と検証は、ビルドに使った作業ツリーから独立して実行できます。

```sh
cargo install --locked --path . --bin bio2rtl
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
```

## ULX3S用のFPGAビットストリームを生成する

[FPGAツールの導入手順](docs/FPGA_REPRODUCTION_ja.md)に従ってYosys、nextpnr-ecp5、ecppackを用意し、リポジトリ直下で実行します。出力先には新しいディレクトリを指定します。

```bash
bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --board ulx3s-85 --run-tools -o build/ulx3s-divider
```

`build/ulx3s-divider/core.sv` がメーカー非依存の機能RTLです。`ulx3s-85/` にはULX3S用ラッパー `top.sv`、端子制約 `pins.lpf`、配置配線済みの書込みファイル `top.bit` が入ります。ULX3Sでの分周器の実装は3 LUT4・3 FFです。I²C GPIO Expanderもビットストリームを生成済みで、実機検査は未実施です。[両設計の生成・SRAM書込み・Dabaoでの検査](docs/FPGA_REPRODUCTION_ja.md)

## bio2specによる仕様抽出とチップの選定基準

bio2specは `bio2rtl deploy` に組み込まれています。次の例ではFPGAツールを起動せずに、BIO機械語と端子設定から設計仕様を抽出し、外部の製品要求と照合します。

```bash
bio2rtl deploy examples/clock_divider_by4/clock_divider_by4.dis \
  --requirements technology/deployment/divider.json \
  --device-db technology/deployment/devices.json -o build/divider-spec
```

`build/divider-spec/report.html` をブラウザで開くか、同じディレクトリの `report.json` を読みます。

| JSONの項目 | 分周器の出力例 |
|---|---|
| `specification` | TICKはGPIO16の入力、OUTはGPIO18のプッシュプル出力。状態変数・演算・イベントを収録。TR-1umの12セルはこの実装の使用量で、必要最小資源は未確認（`null`）。 |
| `product_requirements` | 3.3 V、立上がり入力、4分周はこの例で利用者が指定した条件。最低動作周波数は未指定。 |
| `candidates` | カタログ11候補について、適合判定、必要な変更、根拠、未確認事項を表示。 |

候補ごとの `candidates[].comparisons` に、必要量または実装での使用量、候補側の値、単位、比較方法、判定、双方の数値の出所が入ります。分周器の解析結果は信号2本です。ボードを選ぶと外部リセット1本が加わります。製品側でも最低端子数 `min_signal_pins` を指定すると、設計側の本数と指定値の大きい方を使います。例えば7本を指定すると、GPIOが6本のATtiny402は `INCOMPATIBLE` になります。

| 設計と候補 | 選定に使う数値 | この比較から分かること |
|---|---|---|
| 分周器とATtiny402 | 解析した信号2本、ボードのリセット込みなら3本。候補のGPIOは6本 | 本数は足ります。ファームウェア、端子の多重化、最悪応答時間は別途検証が必要です。 |
| 分周器とSN74HC393 | 製品要求は立ち上がりで4分周。部品は立ち下がりで2・4・8・16分周 | 分周比は一致します。代用するには入力エッジを合わせ、リセット後の出力順序を検証する必要があります。 |
| 分周器とULX3S 85K | 配置配線でFFサイトを83,640個中3個、組合せ論理サイトを83,640個中6個使用 | この型番に収まることを確認しました。分周動作は実機確認済みで、外部端子の速度限界は未測定です。 |
| I²CエキスパンダとTCA9534 | 製品要求400,000 Hzに対し部品上限400,000 Hz。要求アドレス0x42に対し部品は0x20〜0x27 | 速度上限は満たしますが、既存ホストが使うアドレスに応答できず、そのままでは不適合です。ホストの変更を検討する場合は、レジスタ・ID・リセット状態の違いも考慮します。 |

選定は各条件を個別に照合し、適合判定を出す方式です。重み付けによる順位付けは行いません。ある項目が範囲内でも、製品要求すべてに合格したことにはなりません。比較に必要な値が不明なら `UNKNOWN`、要求と能力が衝突する項目は `CONFLICT` です。候補全体の `CONFIRMED` には、同じ設計・製品要求について機能、端子タイミング、電気条件、実機の各検証を満たした証跡が必要です。MCUの処理時間をFPGAのFF数から推定することはできません。

[製品要求ファイル](technology/deployment/divider.json)・[分周器レポート](docs/release-candidate/divider/report.html)・[I²Cレポート](docs/release-candidate/i2c/report.html)

## TR-1um出力例

```bash
bio2rtl check examples/set_after_3_rises/set_after_3_rises.dis
bio2rtl build examples/set_after_3_rises/set_after_3_rises.dis --build-dir build/counter
```

生成したVerilogは `build/counter/set_after_3_rises.structural.v`、回路図は `build/counter/xschem/`、ビルド結果は `build/counter/report.json` に保存されます。コンパイラの全48工程はRustで動作します。Pythonを使用するのは、従来APIからの呼び出し、固定参照版との比較、pip版Zigを使う外部Cツールチェーンです。従来のPython APIを利用する場合は `python -m pip install -e .` を実行し、`BIO2RTL_RUST_FRONTEND` にRust実行ファイルの絶対パスを指定します。

SPICE用のモデル一覧は `bio2rtl prepare-local-models build/counter/spice/set_after_3_rises_core.spice` で生成できます。PDKの場所は `PDK_ROOT` と `PDK` で指定します。既定は `~/pdk/TR-1um` です。従来の `prepare_local_models.py` を実行すると、インストール済みの `bio2rtl` または `BIO2RTL_RUST_FRONTEND` で指定した実行ファイルが同じ一覧を生成します。

## TR-1umデモをCソースから実行する

TR-1um開発の標準環境には、ISHI会の[`OpenEDA-PDK_SetupScript`](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript)で配布されている**OpenSUSI-TR10用WSLイメージ**を使用します。

### 1. WSLイメージを登録する

`OpenEDA-PDK_SetupScript`のREADMEにある **“Image for WSL version of OpenSUSI-TR10 (Tokai Rika)”** を取得し、Windows PowerShellから登録します。

```powershell
wsl --import-in-place ubuntu2204_ishi-kai_EDA .\ubuntu2204_ishi-kai_EDA\ext4.vhdx
wsl -d ubuntu2204_ishi-kai_EDA
```

### 2. bio2rtlを取得する

WSL内で実行します。

```bash
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
```

### 3. 開発環境を準備する

```bash
bash tools/setup_bio2rtl_env.sh
source .venv/bin/activate
```

`setup_bio2rtl_env.sh`はRust実行ファイルを `.venv/bin` にインストールし、外部Cツールチェーン用にZigとRISC-V `objdump` を用意します。`../bio-sim`にBaochip公式`bio-sim`がなければ、その場所へcloneします。

### 4. サンプルを変換する

```bash
bio2rtl run-bio-sim-example ../bio-sim set_after_3_rises
```

このコマンドは次の順に処理します。

```text
main.c → bio-sim → .dis → bio2rtl → TR-1um回路
```

5つのサンプルをすべて実行する場合は次を使います。

```bash
bio2rtl run-bio-sim-example ../bio-sim --all
bio2rtl check-example-signals
```

## 同梱サンプル

| Example | 動作 | TR-1umコアのセル数 |
|---|---|---:|
| `set_after_3_rises` | `TICK`の3回目の立上り後に`OUT=1`を保持 | 16 cells |
| `clock_divider_by4_75pct` | 4周期中3周期をHighにする周期出力 | 11 cells |
| `serial_pattern_1101` | `1101`のserial patternを出力 | 29 cells |
| `clock_divider_by4` | 4分周・50% dutyの周期出力 | 12 cells |
| `i2c_gpio_2bit` | I²Cで制御する2-bit GPIO expander | 122 cells |

各サンプルのBIO Cソースは`examples/<name>/bio_sim/main.c`、同梱`.dis`は`examples/<name>/`にあります。

## 自分のBIOプログラムを変換する

### 1. `bio-sim`で`.dis`を生成する

BIO Cソースを`bio-sim/sw/<module>/main.c`に置きます。

```bash
cd ../bio-sim/sw
python -m ziglang build "-Dmodule=<module>"
```

`my_module`を指定した場合、通常は次のファイルが生成されます。

```text
../bio-sim/sw/my_module/my_module.dis
```

bio2rtlリポジトリへ戻ります。

```bash
cd ../../bio2rtl
```

### 2. `bio2rtl.toml`で外部I/Oを指定する

bio2rtlは`.dis`から内部動作を解析します。ユーザーは`bio2rtl.toml`で、外部pinとBIO GPIOの対応、状態遷移を進める外部pin、physical supportを使用するかを指定します。

BIO GPIO16を`TICK`、GPIO18を`OUT`として使用し、`TICK`のedgeで状態が進む例は次のとおりです。

```toml
schema = "bio2rtl-project-v1.1"
program = "my_module.dis"
name = "my_project"

[[io]]
name = "TICK"
gpio = 16
support = "direct"

[[io]]
name = "OUT"
gpio = 18
support = "gpio_o"

[clock]
mode = "io_edges"
source = "TICK"

[physical_support]
technology = "TR-1um"
```

| TOML項目 | 内容 |
|---|---|
| `program` | 変換する`.dis`のファイル名 |
| `name` | project名 |
| `[[io]].name` | 外部pin名 |
| `[[io]].gpio` | 対応するBIO GPIO番号 |
| `[[io]].support` | `auto`、`direct`、`sda_io`、`gpio_io`、`gpio_o`。省略時は`auto` |
| `[clock].mode` | `io_edges` または `event-equivalent`。固定Quantumの自走PWMには `timing-equivalent` |
| `[clock].source` | 状態遷移を進める外部I/O、またはPWMの時間基準クロック端子 |
| `[physical_support]` | POR/I/O supportを含むfull-chipを生成するときに指定 |

input/outputの方向は`.dis`から推定します。`support=auto`では、推定したI/O用途に対応するsupport回路を選択します。明示したsupportと推定結果が矛盾した場合はbuildを停止します。

イベント回路には外部GPIOを、固定QuantumのPWMには時間基準に使う外部クロックを指定します。各ビルドは証明の範囲・動作条件・TR-1um面積・処理時間・メモリを `circuit_specification.md` と `circuit_specification.json` に保存します。単一コアのGPIO用サイクル等価方式では、電源投入とAPBからの起動、起動後に外部から与えるチップリセットを扱います。[時間条件の検証手順とPWM例](docs/VERIFICATION.md)

`bio2rtl analyze-sampling` は入力を半クロックごとに自由に変化させ、BIOがGPIOを読む最短・最長間隔を公式RTLから求めます。[実行手順と対象条件](docs/VERIFICATION.md)

### 3. `bio2rtl init`でTOMLを生成する

```bash
bio2rtl init <path-to-program.dis> --io TICK=16 --io OUT=18 --clock TICK -n my_project
```

coreだけを生成する設定ファイルは`--core-only`で作成できます。

```bash
bio2rtl init <path-to-program.dis> --io TICK=16 --io OUT=18 --clock TICK -n my_project --core-only
```

利用可能なオプションは次で確認できます。

```bash
bio2rtl init --help
```

### 4. 設定確認とbuild

```bash
bio2rtl check <path-to-program.dis>
bio2rtl build <path-to-program.dis>
```

`check`は`.dis`、TOML、GPIO割当、clock source、support指定の整合性を確認します。`build`はsemantic解析、回路最適化、TR-1um mapping、検証、netlist/Xschem出力まで実行します。

`bio2rtl.toml`を`.dis`と別の場所に置く場合は`-c`で指定します。

```bash
bio2rtl build <path-to-program.dis> -c path/to/bio2rtl.toml
```

## 生成物

TR-1um用の `build` コマンドの出力は次のとおりです。

| ファイル | 内容 |
|---|---|
| `build/<project>.structural.v` | TR-1um standard cellで構成したstructural Verilog |
| `build/xschem/<project>_core.sch` | 配線済みのcanonical core schematic |
| `build/xschem/<project>_core.sym` | core symbol |
| `build/xschem/<project>_tb.sym` | testbench用symbol |
| `build/GLOBAL_SEMANTIC_MAP_PROOF.json` | semantic mapping proof |
| `build/SELECTED_PHYSICAL_MAP_PROOF.json` | 採用したphysical mappingのproof |

`[physical_support]`を指定した場合は、次も生成します。

| ファイル | 内容 |
|---|---|
| `build/xschem/<project>_fullchip.sch` | core、POR、I/O supportを接続したschematic |
| `build/xschem/<project>_fullchip.sym` | full-chip symbol |
| `build/xschem/support/` | buildで使用したsupport回路 |

v1.2.1では`*_manual.sch`と`*_core_phy.*`を生成しません。TR-1um standard-cell coreは`*_core.sch`に統一しています。

## Core-only build

TOMLから`[physical_support]`を削除すると、TR-1um standard-cell coreだけを生成します。

```toml
# [physical_support] を記述しない
```

この設定でもsemantic解析、TR-1um mapping、core schematic生成、mapping proofを実行します。POR、`sda_io`、`gpio_io`、`gpio_o`、full-chip schematicは生成しません。

v1.2.1では、core mappingがphysical-support recipeに依存しないように処理を分離しました。同じ`.dis`とI/O設定を使った場合、physical supportの有無でcanonical coreの論理内容は変わりません。

## TR-1um physical support

次の設定を追加すると、digital coreにPORとI/O supportを接続します。

```toml
[physical_support]
technology = "TR-1um"
```

現在のsupport回路は`technology/tr1um_hand_support_v1/`にあります。

| 回路 | 使用条件 | 主な構成 |
|---|---|---|
| `por.sch` | power-on reset | RR: W=2.8 µm / L=60 µm ×8、CSIO: 110 × 110 µm ×4、INV_X2、BUF_X4 |
| `sda_io.sch` | open-drain出力とpin入力が必要 | BUF_X1、BUF_X2、BUF_X4、NMOS: W=30 µm / L=1 µm / m=9 |
| `gpio_io.sch` | push-pull出力とreadbackの両方が必要 | NAND2、AND2_X1、BUF_X1、BUF_X2、PMOS: W=30 µm / L=1 µm / m=27、NMOS: W=30 µm / L=1 µm / m=9 |
| `gpio_o.sch` | readback不要のpush-pull出力 | NAND2、AND2_X1、PMOS: W=30 µm / L=1 µm / m=27、NMOS: W=30 µm / L=1 µm / m=9 |

I/Oごとの接続は次のようになります。

| I/O用途 | 接続 |
|---|---|
| 通常input | 外部pinをcore inputへ直接接続 |
| open-drain | `PAD`を外部pin、`IN`をcore入力、`LOW`をdrive-low制御へ接続 |
| readback付きpush-pull / bidirectional | `gpio_io`を使用し、`INPUT_VALUE`をcoreへ返す |
| readback不要のpush-pull | `gpio_o`を使用し、`OUT/OUT_B`と`DIR/DIR_B`でoutput dataとoutput-enableを制御 |

`i2c_gpio_2bit`ではSCLに`direct`、SDAに`sda_io`、GPIO0/1に`gpio_io`を使用します。

現在の`fullchip`が自動生成する範囲はdigital core、POR、I/O supportまでです。ESD回路とpad ringは生成しません。

## bio2rtlが行う処理

bio2rtlは`.dis`から外部I/Oの変化と内部状態の関係を解析し、その動作を専用の状態回路と組合せ回路へ変換します。主な処理は次のとおりです。

- **Feasible symbolic execution / event semantics**: 実行可能な分岐とI/O eventを抽出する
- **Reachable-state reduction**: 到達しない状態を除外する
- **State quotienting / storage reduction**: 外部動作が同じ状態を統合し、必要なstorageを求める
- **Architecture recovery**: counter、shift register、FSM、latch、GPIO data/directionなどの構造を抽出する
- **Boolean minimization**: care/don't-care条件を使って論理式を縮小する
- **Global logic sharing**: 複数の出力で共通する論理を共有する
- **Dead-cone elimination**: 保存状態と外部出力のどちらにも影響しない組合せ論理を除去する
- **TR-1um mapping**: 生成した論理をTR-1um standard cellへ割り当てる
- **Semantic/physical proof**: 元のsemantic modelとmapping後の回路の対応を検査する

この処理はI²C専用ではありません。同梱例では、edge回数の計数、周期波形、serial pattern、I²C GPIO expanderを同じcompiler flowで処理しています。

## TR-1umバックエンドの検証範囲（v1.2.1）

TR-1umの回帰試験には、外部I/Oのエッジで状態が変化する小規模な回路のBIO逆アセンブル（`.dis`）を使用します。

Generic compilerのwhole-equivalence proofは、到達可能なsemantic stateがおおむね`2^20 = 1,048,576`以下のB20範囲を対象とします。この値は物理FF数の上限ではありません。元プログラムのregister幅や生成回路のFF数が20 bitを超えていても、proofが扱う到達可能semantic stateがB20内なら処理対象になります。

未対応命令、I/O用途を一意に決められない設定、proof contradictionを検出した場合はbuildを停止します。

## 検証

v1.2.1のrelease regressionでは、同梱5例について設定検査、full build、mapping proof、Xschem auditを実行します。4つの単純exampleは生成済みstandard-cell netlistから出力列を計算し、期待列と比較します。I²C exampleはdirected transactionでACK、GPIO write/read、連続read、wrong-address NACKを確認し、最終mapping proofも確認します。

リポジトリ内の`.dis`から同じ回帰を実行する場合は次を使います。

```bash
make release-regression
```

BIO Cソースから`.dis`も作り直す場合は、標準WSL環境で次を実行します。

```bash
bio2rtl run-bio-sim-example ../bio-sim --all
bio2rtl check-example-signals
```

詳細な検証項目は[`docs/VERIFICATION.md`](docs/VERIFICATION.md)にあります。

## 利用方法の例

Baochip上でI/O処理をCで試作し、端子の動作が決まったら、そのBIO機械語からFPGA向けの汎用RTLやTR-1umの専用回路を生成できます。bio2specのレポートでは、既知の要求を満たす半導体候補と、採用前に検証が必要な条件を確認できます。

## License

bio2rtlはApache License 2.0で公開しています。

bio2rtlを使用して生成したユーザー回路に、bio2rtlのApache-2.0ライセンスが自動的に適用されるわけではありません。PDKや第三者IPを使用する場合は、それぞれの利用条件を確認してください。
