# 大規模BIOの演算器共有とサンプル契約

3,940バイトのmixerと4,076バイトのフィルタを同じ機械語のままULX3S 85KとTR-1umへ変換した。25 MHzを指定したFPGA配置配線後の推定Fmaxは83.73 MHzと68.10 MHz。プロジェクトの入力処理速度はどちらも25,000,000 / 16,384 = **1,525.88サンプル/秒**である。[全段階の時間・RSS・クロック数・ハッシュ](results.json)

## 使い方

既存の `[clock].mode = "sample-equivalent"` のプロジェクトで、`[timing].word_implementation = "shared"` を指定する。既定の `"combinational"` は従来の回路を生成する。`"simplified"` は組み合わせのまま不要なマスクと到達しない演算を除く。小規模プログラムの設定変更は不要。整数分周の同期入出力に対する時間等価・共有演算器の指定と検査は[時間等価deployの資料](../shared-timing/README.md)に示す。[設定例](mixer/project.toml) · [既存のサンプル契約](../sample-deployment/README.md)

リポジトリ直下で実行する。RTL生成までに必要なのはRust版CLIとリポジトリのデータである。FPGAの実装にはYosys・nextpnr-ecp5・ecppack、TR-1umの変換と証明には対応するYosys/ABCを使用する。出力先には空のディレクトリを指定する。

```sh
cargo build --release --locked
cli="$(pwd)/target/release/bio2rtl"
mkdir -p build/word-demo
cp tests/spec/acceptance/listings/mixer.dis build/word-demo/program.dis
cp docs/word-scheduling/mixer/project.toml build/word-demo/project.toml
input=build/word-demo/program.dis
project=build/word-demo/project.toml
"$cli" deploy "$input" -c "$project" --board ulx3s-85 -o build/word-demo/portable
bash build/word-demo/portable/ulx3s-85/build.sh
"$cli" build "$input" -c "$project" --work-dir build/word-demo/work --build-dir build/word-demo/tr1um
BIO2RTL_PROFILE_WORDS=1 "$cli" spec "$input" -o build/word-demo/spec
```

各入力のフォルダには実際に生成した `core.sv`、設定、デプロイ時点のレポート、段階割当表、ボード制約、ビットストリーム、マップ済みVerilog、証明の結果を保存した。拡張子 `.gz` はgzipで展開する。`report.json` は外部ツール起動前の記録であり、その後の各ツールの終了・タイミング・証明は `results.json` と `tr1um-proof.json` に記録した。[mixer](mixer) · [フィルタ](filter) · [scramble](scramble) · [alternator](alternator) · [channels](channels)

## クロックとデータの契約

受付エッジを0とする。同期済みGPIOを保存し、直前のサンプルでステージングされたDATAとOEを公開する。エッジ1からNまで、元のワード依存順に1演算ずつ実行し、N+1で全次状態を同時に確定する。次回受付はN+2以降。演算途中の入力変化は保存済み入力に影響しない。再起動は途中の転送を破棄する。汎用RTLを直接インスタンス化する場合は呼出し側がストローブ間隔を守る。ボードラッパーは2段同期と設定周期のストローブを生成する。

生成時に必要間隔と利用可能クロック数を比較する。mixerでは1,370クロックの設定を拒否し、1,371を受理した。これはサンプル間の内部処理期限である。BIO起動、命令退役や実機の入力アパーチャに関する保証は既存の別契約で扱う。同期段で見えない短パルス、外部リセットのアナログ条件、経路遅延を含む端子波形の一致は未証明。[期限の負例と全入力の結果](results.json)

## 実装結果

| BIO | バイト | 演算段階N / 一時ワード | COMB / FF | BRAM / DSP | 配置後MHz | TRセル / DFFR | セル面積 µm² | 最長セル段 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| mixer | 3,940 | 1,369 / 2 | 1,168 / 182 | 0 / 0 | 83.73 | 5,918 / 266 | 14,765,856.38 | 22 |
| 非線形フィルタ | 4,076 | 2,603 / 4 | 1,406 / 193 | 4 / 0 | 68.10 | 11,439 / 255 | 26,288,926.34 | 32 |
| scramble | 2,596 | 898 / 3 | 1,027 / 214 | 0 / 0 | 77.87 | 5,418 / 297 | 13,953,496.18 | 35 |
| alternator | 920 | 306 / 2 | 608 / 180 | 0 / 0 | 97.25 | 3,052 / 264 | 8,949,684.12 | 33 |
| channels | 1,576 | 646 / 3 | 1,524 / 237 | 0 / 0 | 73.50 | 5,515 / 329 | 14,935,170.60 | 39 |

BRAMはECP5のDP16KD、DSPはMULT18X18D。TR面積はセルライブラリの合計で、配線面積と端子パッドを含まない。ASICの段数は実際のマップ済みネットリストでFFを境界として数えた。セル遅延ライブラリを用いたASIC速度の算定、ボードへの書込みと実測、配置配線後ネットリストの形式検証は未実施。全5入力の合成・配置・ビットストリーム作成は成功した。

### 同じプロジェクトによる前後比較

| 測定 | mixer 基準 → 共有 | フィルタ 基準 → 共有 |
|---|---|---|
| 通常spec 時間 / ピークRSS KiB | 7.88 s / 1,355,436 → 0.29 s / 43,316 | 0.20 s / 72,636 → 0.71 s / 72,428 |
| 通常デプロイRTLのワード数 → 簡約版 | 1,977 → 993 | 2,681 → 1,520 |
| 25 MHz制約、COMB / FF | 11,496 / 80 → 1,168 / 182 | 4,633 / 41 → 1,406 / 193 |
| 配置配線後推定Fmax | 1.41 → 83.73 MHz | 1.81 → 68.10 MHz |
| TR-1um | 60 sで打切り、未証明の中間マップ44,650セル・108,466,926.10 µm² | 60 sで定数条件証明を打切り、セル数・面積未確定 |
| 共有版FPGA合成 秒 / KiB | 17.54 / 206,052 | 31.65 / 213,744 |
| 共有版配置配線 秒 / KiB | 24.56 / 313,788 | 34.95 / 316,636 |
| 共有版TR生成・検証 秒 / KiB | 73.68 / 332,596 | 146.48 / 619,112 |

基準バイナリは `f827ffdffcf6bf54e8d2b4f407601e0cde5f46e7`。基準のFPGA数値はABC-LUT4の代替経路。どちらも配線完了後に25 MHz違反で終了した。前回評価のmixerは11,495 COMB、79 FF、1.54 MHzだった。標準WASM ABC9では両入力ともRTL読込みに成功し、深い論理を処理するXAiger再帰でスタック枯渇。階層保持と使用版の `-noabc9` でも解消しなかった。ネイティブYosys 0.9は合成できたが、そのJSONを今回のnextpnrが受理しなかった。共有版は同じ標準ABC9・同じ25 MHz制約で完走した。マルチサイクル例外は使っていない。

`BIO2RTL_PROFILE_WORDS=1` はデコード、退役CFG、初期化・更新DAG、ビット閉包、正規化、部分回路、BDD、機能照合の個数・時間とプロセスの累積ピークRSSをstderrへ出す。FPGAのRTL読込み、合成、配置配線、パックは別プロセスで計測した。TRの定数証明・合成・マッピング・回路証明は個別時間とビルド全体のRSSを記録した。時間はこの開発環境での実経過時間で、一部並列実行している。タイムアウトで打切った外部コマンドのRSSは回収できた子プロセスの範囲に限る。[段階測定](results.json)

## どこまで証明したか

| BIO | 機械語由来の更新式 → 従来サンプルRTL | 従来RTL → 共有回路 | 独立参照の有限比較 |
|---|---:|---:|---:|
| mixer | 43義務 PASS | 7義務 PASS | 301/301 |
| フィルタ | 51義務 PASS | 9義務 PASS | 56/56 |
| scramble | 31義務 PASS | 7義務 PASS | 56/56 |
| alternator | 17義務 PASS | 7義務 PASS | 56/56 |
| channels | 31義務 PASS | 7義務 PASS | 56/56 |

各中間境界の値と保持ビットを証明してから後続のSATで共有する。2状態のchannelsでは状態ごとの依存円錐を分割し、元式の射影外ビットを元式のまま残す。独立参照との比較では途中クロックで入力を変化させ、公開の保持、途中リセット、再開も確認した。フィルタの外部出力は1ビットであり、有限比較だけでは内部32ビット演算の証明にならない。

共有回路の証明器は発行済みの従来RTLの式を読み、各演算器と引数選択を任意のワード値・全実行段階で照合する。最後に生存期間、全状態、制御カウンタ、スナップ、DATA/OEの遷移を検証する。確認済みの演算器だけを共通境界に置く。さらにASICの同期段・位相・マスク・リセットと共有コアの接続を検査し、標準セルに落とした後の全保持ビットと出力を既存のリセット・1クロック帰納証明で比較した。起動を含むL4はUNKNOWN。今回の共有回路は初期化済みのサンプル等価で、時間等価・サイクル等価の対応件数には加えていない。

mixerの一括証明は150秒打切り。前段の分割では最大17,976変数・43,128節、壁時計時間合計458.44秒、最大118,416 KiB。共有への分割は最大69,104変数・177,693節、40.46秒、103,800 KiB。フィルタは一括81,031変数・215,347節でソルバー時間切れ、分割前段は最大4,703変数・7,419節、252.66秒、145,352 KiB。共有への分割は最大127,756変数・329,123節、155.46秒、194,484 KiB。各義務の値を参照できる。[mixerの前段](mixer/source-proof.json) · [mixerの共有回路](mixer/binding-proof.json) · [フィルタの前段](filter/source-proof.json) · [フィルタの共有回路](filter/binding-proof.json)

## 回帰・再現

開発用証明にはnative Yosys、配置配線にはECP5対応Yosys/ABC・nextpnr・Trellis、RTLの有限比較にはVerilator 5.020（またはIcarus Verilogの `iverilog` と `vvp`）を用意する。環境変数 `YOSYS`、`NEXTPNR_ECP5`、`ECPPACK`、`IVERILOG`、`VVP` で各実行ファイルを指定できる。

```sh
cli="$(pwd)/target/release/bio2rtl"
export BIO2RTL_PROOF_YOSYS="$(command -v yosys)"
out=build/word-evaluation
for n in mixer filter scramble alternator channels; do
  python3 tests/timing/word_schedule/evaluate.py "$cli" "$out" "$n" --kind combinational --targets || exit 1
  python3 tests/timing/word_schedule/evaluate.py "$cli" "$out" "$n" --kind shared || exit 1
  "$cli" spec "$out/$n/shared/program.dis" -o "$out/$n/spec" || exit 1
  cp "$out/$n/combinational/deployment/core.sv" "$out/$n/spec/sampled-circuits.sv"
  if [ "$n" = channels ]; then
    python3 tests/spec/circuits/partition.py "$BIO2RTL_PROOF_YOSYS" "$out/$n/spec" --per-root || exit 1
  else
    python3 tests/spec/circuits/partition.py "$BIO2RTL_PROOF_YOSYS" "$out/$n/spec" || exit 1
  fi
  python3 tests/timing/word_schedule/asic_boundary.py "$BIO2RTL_PROOF_YOSYS" \
    "$out/$n/shared/deployment" "$out/$n/shared/tr1um" \
    "$out/$n/combinational/deployment/core.sv" "$out/$n/asic-boundary" || exit 1
done
python3 tests/timing/word_schedule/mutations.py "$BIO2RTL_PROOF_YOSYS" \
  "$out/alternator/combinational/deployment/core.sv" "$out/alternator/shared/deployment" "$out/mutations"
cargo test --all-targets --all-features --locked
make release-regression
```

試験用のBIO 3本はRTL変更前のコミットで固定した。公式のリンク後エラッタ検査を全3本に適用し、同じ機械語を公式APBシミュレータでもQ=16,384で各56入力比較した。外部仕様・機械語・刺激列・期待値を再利用できる。[固定評価セット](../../tests/timing/word_schedule/README.md) · [回帰の結果](regressions.json) · [反例・未対応条件](../research-questions/word-scheduling/README.md)
