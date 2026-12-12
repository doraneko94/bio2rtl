# 複数のGPIOアクセスを持つ時間等価RTL

`timing-equivalent` のスナップ経路で、一つのQuantum内の複数のGPIOオペランドと、別のQuantumで取得する値を扱う。DATAとOEをステージングに書いた命令と、ピンが変化するエッジの両方を検査する。

| 実行の形 | 生成する回路 | 外部での観測 |
|---|---|---|
| 同じQuantum内の再読取り | 従来の単一転送DAG。同じ入力バンクを参照して各命令と条件分岐を実行する | 捕捉後の端子変化やステージング書込みは凍結値に影響しない |
| 異なるQuantum間の取得 | 待機後の処理区間を選ぶ制御状態と、境界を越えて使うワードを保持する | 次のスナップの同期入力は独立。直前の処理区間のDATA・OEを公開する |
| 条件付きの再待機 | 入力と旧状態から次の処理区間を選ぶ。同一区間への遷移も許す | 相手が応答しない間は同じ待ち状態を任意回繰り返せる |
| ライブ端子を命令実行中にポーリング | イベント等価経路と、対応回路の専用サイクル等価経路を利用できる | 退役命令数からACLKやACKの期限を推定しない |

## 時間と証明の読み方

基準は公式BIOと同位相のACLK。コア0の入出力スナップを有効にし、同期バイパス・反転を無効にする。整数分周のスナップをTとすると、同期器が参照する端子値はT−2、凍結はT、ゲート解除によるコアのエッジはT+1。各区間の最後に得たステージング値は次のスナップで公開される。生の端子値には自己駆動、外部ドライバ、解放時のプルアップが影響する。

`spec` の `functions.evidence.io_sequence` は各イベントの入口PC、命令PC、分岐先、読取り、ステージング更新、待機を示す。経路長の単位は退役命令。`deploy` の `report.json` はイメージに対応する公式CPU・登録済み命令RAMの証跡を使う。`operand_reads` と `register_write_strobes` の範囲は各入口の命令カットポイントから数えた進行ACLKであり、物理ピンでの取得・公開時刻は `io_schedule` にある。`deadline.safe_cpu_period` は全分岐について安全な周期の上界から求めた十分条件。複数の待機を実装する場合、`epochs.live_by_entry` の各GPRとDATA・OE・MASKが対応関係を成す。`phase_word` は生成回路の制御状態を格納するために転送DAG内で予約したワードである。

各入口について公式命令の任意の有効分岐、任意の入力、次の待機先、そこで生存するGPR、GPIOの3バンクをSATで比較する。境界で死んでいるGPRには比較の両側で独立の自由変数を許す。スナップをまたぐループはこの一段の証明を繰り返す。区間内で物理的な待機を伴わずに巡回できる場合、初期区間が一意でない場合、期限が足りない場合には証明を閉じない。起動証明の条件とL4の判定は報告書の `startup` にある。

## 固定4入力

設定は25 MHz、Q=512、実効スナップ周期20.48 µs。入力は32サンプル。標準ホスト起動から各17,440 ACLKで生成RTLと公式端子のDATA・OEを比較した。いずれも初期化後の帰納証明はL1〜L3 PASS、指定の起動条件での有限比較はPASS、任意起動のL4はUNKNOWN。

| BIO | 命令バイト | 入力値の使い方 | 安全なCPU周期の十分値（ACLK） | TR-1umセル数 | ULX3S配置後Fmax（MHz） |
|---|---:|---|---:|---:|---:|
| [paired_flags](paired_flags/report.json) | 56 | 同じスナップで2本のフラグを読む | 48 | 172 | 330.36 |
| [serial_parity](serial_parity/report.json) | 76 | サンプルしたクロックの立上りでのみ2回目を読みパリティを更新 | 60 | 180 | 307.22 |
| [two_epochs](two_epochs/report.json) | 60 | 初回のビットを保存し、次回の別のビットと比較 | 40 | 188 | 307.69 |
| [open_reply](open_reply/report.json) | 56 | 要求でLowを駆動し、別のスナップで解放。どちらの待ちも継続可能 | 32 | 203 | 277.24 |

FPGAの制約は25 MHz。Fmaxは配置配線ツールが見積もった内部クロック上限である。入力受付は構成したQとACLKで定まり、基板の短パルス応答、非同期入力のアパーチャ、実機動作は未評価。共有演算器との組合せ、初期化、配置資源、ピン誤差の負例は [評価結果](results.json) と [反例](negatives.json) にある。公式BIOによる既存I²C取引の試験結果は [ライブポーリングの記録](../../research-questions/io-timing/live-polling/README.md) にまとめた。

## 取得時刻、端子の読み返し、期限の検査

`two_epochs` の2回の取得は異なるスナップに属する。第1回にbit 0を取り込んだ後、第2回に入力を変えても保存値は変わらない。標準起動、外部入力の同期段、待機PC、マスク、ステージング値、公開値をスナップごとに確認できる。[公式RTLの境界波形](two_epochs/snapshots.csv)

追加の `readback` はプルアップ付きのGPIO16に対して、二つの読取りの間にOEを変更する。GPIO17には捕捉していたGPIO16のレベルを出力する。公式APBと生成回路の17,440 ACLKの有限比較、独立の命令モデルと端子のL1〜L3検査が通った。[公式端子とバンクの波形](readback/snapshots.csv) · [証明結果](readback/report.json)

追加の `gated_pair` は解除直後に状態を反転し、1周期おきにGPIOを2回読み、間の周期には1回も読まない。退役照合器が機械語から求めた全読取りPCと各待機区間を検証するため、最初の命令がGPIO読取りであるという制約を外せた。32サンプルの端子比較とL1〜L3が通った。[状態更新と端子の証明](gated_pair/report.json)

同じ `two_epochs` の初期化後の契約でも周期を変えて検査した。今回の退役時間の上界からはQ=40で十分で、Q=39は期限検査が拒否した。到達可能な全経路での最短周期は未確定。[設定別の結果](period-boundary.json)

## ホストの設定順序

`two_epochs`、`open_reply`、`gated_pair` で開始位相とホスト設定順序も変えた。開始前に19 ACLK待つ試験と、停止中に分周器を再起動し37 ACLK後にコアを起動する試験は3本とも有限比較を通過した。コアを先に起動してからスナップを設定すると、`two_epochs` と `gated_pair` の公式BIOはACLK 33124にGPIO16のOEを立てた。同時刻に生成回路の端子は解放されている。この起動順序は標準起動の時間契約の外にある。`open_reply` の同順序での一致は試験波形上の結果である。[最初の相違とAPBの時刻](host-order.json)

## 再現

ルートディレクトリで実行する。Rustツールチェーン、Yosys、Icarus Verilog、VerilatorとC++コンパイラを使用する。FPGA再構築にはnextpnr-ecp5とProject Trellisを使う。BIO_SIMは検証済みのupstreamコミット7e9c9615e1c900c7ddae1c4645a87078b217abc3、OBJは同じソースの公式APB Verilatorオブジェクトディレクトリを指す。通常の `spec` はこれらの開発用検証ツールを必要としない。

```sh
cargo build --release --locked --bin bio2rtl --example check-retirement-control --example check-gpio-composition --example prove-counter-projection
export BIO2RTL="$PWD/target/release/bio2rtl"
export BIO2RTL_PROOF_YOSYS="$(command -v yosys)"
D="$PWD/build/reproduce-multiple-gpio"
mkdir -p "$D"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$D/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tools/bio_reference/composition/build_observer.sh "$BIO_SIM" "$OBJ" tests/timing/startup/trace.cpp "$D/observer"
for n in paired_flags serial_parity two_epochs open_reply; do
  f="tests/timing/multiple_gpio/listings/$n.dis"
  bash tests/timing/startup/run.sh "$f" 512 "$D/$n" "$D/projection" "$D/observer/observe"
  bash tests/timing/multiple_gpio/board.sh "$f" "$D/$n" "$D/$n/board"
done
for n in gated_pair readback; do
  bash tests/timing/startup/run.sh "tests/timing/multiple_gpio/feedback/$n.dis" 512 "$D/$n" "$D/projection" "$D/observer/observe"
done
python3 tests/timing/multiple_gpio/mutations.py "$D" "$D/negatives" "$BIO2RTL_PROOF_YOSYS"
```

生成済みの証明入力から正式deployだけを繰り返す場合は次のコマンドを使う。

```sh
"$BIO2RTL" deploy tests/timing/multiple_gpio/listings/open_reply.dis \
  -c "$D/open_reply/project.toml" --timing-evidence "$D/open_reply/evidence" \
  --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$D/recheck"
```

`core.sv` のトップは `sampled_loop`。外部端子は `time_ref`、`reset`、`gpio_sample[31:0]`、`data[31:0]`、`oe[31:0]`。ボードではOEに従い端子を駆動または解放し、解決されたレベルを入力へ戻す。[テスト入力・参照値](../../../tests/timing/multiple_gpio/) · [時間等価RTL](open_reply/core.sv) · [TR-1um回路](open_reply/structural.v)

## 既存回路の回帰

Rustは `cargo test --all-features --all-targets --locked` で160件、失敗0件。固定44入力の機能回路グラフと半導体選定結果を再生成して照合した。初期化後の全体証明は一括37件、フィルタの分割証明を合わせて38件。さらに分周器とI²Cのイベント転送2件を条件付きで確認した。12入力のサンプルdeployは12件通過し、既存の組み合わせ回路による厳密時間経路は11件通過した。mixerは同じ120秒の予算でコンパイル中に時間切れとなり、演算器共有を指定した別の時間契約では通過した。[入力別の結果・回路面積・ビットストリームハッシュ](regression.json)

既存44入力の検証は `tests/spec/circuits/architectures.py` の `--prove-with`、続いて `tests/spec/circuits/partition.py` を使用する。TR-1umは `make release-regression` と `cargo run --example compare-mapped -- build/release_regression --executable-listings`、ULX3Sは `bash tools/reproduce_fpga.sh "$D/legacy-fpga"` と `python3 tests/deploy/verify_reproduction.py "$D/legacy-fpga"` を使用する。既存の起動、サイクル、演算器共有の入力と前提条件は各手順に記載した。[起動検証](../startup/README.md) · [演算器共有](../../shared-timing/README.md) · [専門ICの位相回路](../../phase-source/README.md)
