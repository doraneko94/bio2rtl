# 共通クロックにおける演算器共有とBIOの起動

整数分周、core 0、2段入力同期、入出力とも同一のQuantumスナップを選んだ機械語を対象とする。正式な `deploy` は命令退役、ワード演算、端子、配置済みの論理の証跡を確認する。確認範囲と成立条件は、各入力の `report.json` の `deadline`、`levels`、`startup` に記録される。

## 発生時刻

最後に分周器をリセットした有効エッジをRとする。標準起動ではR+2の空スナップでDATA、OEとも0を維持する。R+Q+3で最初の機能スナップを行う。この時点Tで2段同期器の値を保存し、以前のステージングバンクを端子へ公開する。ワード演算N段をT+1からT+Nまで実行し、T+N+1で次状態とステージングバンクを一括更新する。今回取得した値に対するDATA・OEの公開はT+Q。途中の外部入力変化は、受付済み処理から隔離される。リセットは進行中の処理を破棄する。

ホストは命令バンク、整数分周器、core選択、入出力スナップを設定し、公式CPUが最初の処理スナップまでに指定された待機へ到達する必要がある。未使用コアや別のホスト操作が同じ端子を更新しないこと、空スナップまでのステージングバンクと公開バンクの値、PC 0到達時刻の上限など、個別の前提は起動証跡にある。ACLK数、実際にコアへ届いたリセットエッジ、レジスタの初期化、命令RAMの最終読み出しは別々に検査する。

各分岐の後続PCに、登録応答付き命令RAMと公式CPUの証明で得たエッジ数を割り当てた。レベル要求や命令数を周期へ換算する操作は不要である。再受付は演算器側のN+2と、公開・ゲート解除・待機への復帰を含むCPU側の上界の双方で決まる。分岐ごとの経路長と最初の待機への初期化時間は各入力の証跡に含む。全入力で最小となる周期の証明は別の課題である。

## 分割証明

同じロードイメージの各PCについて公式CPUの読み出し、書き込み、分岐先、待機を検証し、退役列とブート・反復時のワード転送を比較する。中間境界では、置換前の右辺同士と最終結果を、先行境界の任意値について同時に検証する。境界順序を両方のDAGで照合する。ワードの既知ビットは初期値の包含と次状態の閉包を検査する。端子で観測可能な部分だけに幅を削った回路と、公式CPUとの全生存ワードの対応を使い分ける。

実際の共有コアを対象に、演算器、スロット選択、ライブ範囲、1エッジ遷移、コミット、リセットの義務を検証する。その後に限り、共有コアを証明済みのサンプル転送として端子帰納に接続する。端子側は任意の許容入力について2段同期、分周位相、公開DATAとOE、空スナップを比較する。TR-1umの証跡は同じソースの全保持ビットとマッピング後の論理を比較する。25 MHzボードの配線・タイミングレポート、公式APB上の有限比較、任意の電源投入状態からのL4は個別に記録する。

## 再現

リポジトリのルートから実行する。公式RTLはbio-simコミット `7e9c9615e1c900c7ddae1c4645a87078b217abc3`。下の例ではネイティブYosysとZ3、TR-1um用にプロジェクトが指定する合成ツールを使用する。ボード評価には別途ECP5対応Yosys/ABC、nextpnr-ecp5、Project Trellisを使用する。通常の `spec` はこれらの開発用証明ツールを起動しない。

```sh
cargo build --release --locked --bin bio2rtl --example prove-counter-projection \
  --example check-retirement-control --example check-gpio-composition
cli=$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")
export BIO2RTL_PROOF_YOSYS=$(command -v yosys)
: "${BIO_SIM:?set BIO_SIM to the pinned official bio-sim checkout}"
d=build/reproduce-shared-time
mkdir -p "$d"
"$(dirname "$cli")/examples/prove-counter-projection" "$BIO_SIM" "$d/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
n=mixer
bash tests/timing/shared_time/run.sh "$cli" "$d/projection" "$BIO_SIM" \
  "docs/shared-timing/$n/program.dis" "docs/shared-timing/$n/project.toml" "$d/$n" "$BIO2RTL_PROOF_YOSYS"
python3 tests/timing/shared_time/frontier.py "$d/$n/deploy/tr1um/schedule.json"
python3 tests/timing/shared_time/board.py "$d/$n/deploy/core.sv" \
  "docs/word-scheduling/$n/ulx3s-85" "$d/$n/ulx3s"
```

`deploy/core.sv` のトップは `sampled_loop`。ボードラッパーは既存のピンマップを使い、同じクロックを供給する。実機の時刻原点はリセット同期器出力で決まる。各 `.gz` はgzipで展開できる。[従来の組み合わせ回路と共有回路](../word-scheduling/README.md) · [再現用の負例と制限](../research-questions/shared-timing/README.md)

### 公式端子列との有限比較

公式シミュレータから起動時の命令RAMを読み戻し、同じAPB設定から得た各ACLKのパッド値をIcarus Verilogで生成RTLへ再生する。以下の `OBJ` は固定版bio-simをVerilatorでビルドしたオブジェクトディレクトリ。コマンドは機械語とRTLのSHA-256、基準クロックでの観測数、最初に待機またはステージング値が異なる時刻を記録する。[公式観測器のビルド条件](../io-timing/startup/README.md)

```sh
bash tools/bio_reference/composition/build_observer.sh "$BIO_SIM" "$OBJ" \
  tests/timing/startup/trace.cpp "$d/observer"
python3 tests/timing/shared_time/replay.py "$d/observer/observe" \
  "$d/$n/evidence/cpu/imem.bin" "$d/$n/deploy/tr1um" "$n" 16384 \
  "$d/$n/replay" --expect-match
```

追加3入力の公開プロジェクトでは上の分周値を512とする。演算中にリセットを入れた破壊例や異なるQの証跡を差し替えた負例も再生できる。[再現コマンドと反例](../research-questions/shared-timing/README.md)

## 測定結果

周回は待機命令を含む進行エッジ数の経路範囲。安全Qにはさらにゲート・待機書き込み・次のスナップまでの余裕を含む。ブート欄はPC 0から最初の待機までの上界（進行エッジ数）。実証Qは同じ設定で起動条件を接続したdeployの結果。

|入力|CPU周回|安全Q|内部演算N|共用器受付間隔|ブート|実証Q / L3|
|---|---:|---:|---:|---:|---:|---|
|[mixer](mixer)|3915–3916|3920|1369|1371|30|16384 / PASS|
|[filter](filter)|3919–4064|4068|2602|2604|18|16384 / PASS|
|[scramble](scramble)|2575–2576|2580|898|900|26|16384 / PASS|
|[alternator](alternator)|899–900|904|306|308|26|16384 / PASS|
|[channels](channels)|1555–1556|1560|518|520|26|16384 / PASS|
|[dual_lane](dual_lane)|52–53|57|24|26|22|512 / PASS|
|[quota_gate](quota_gate)|40–44|48|23|25|18|512 / PASS|
|[turnaround](turnaround)|44–45|49|17|19|22|512 / PASS|

25 MHz、Q=16,384での処理速度は1,525.88入力/秒、取得から対応するバンク公開まで655.36 µs。Q=512では48,828.125入力/秒、20.48 µs。最初の機能スナップはそれぞれR+16,387、R+515。ピンで変化してからの遅延には、変化の位相と2段同期の時間が加わる。

|入力|従来共有 COMB / FF|時間共有 COMB / FF|従来 → 時間共有 Fmax MHz|従来 → 時間共有 TR-1umセル|時間共有 面積 µm²|証明を含むdeploy 秒 / 最大RSS MiB|
|---|---:|---:|---:|---:|---:|---:|
|mixer|1,168 / 182|1,516 / 182|83.73 → 86.90|5,918 → 5,999|15,165,438.44|540.3 / 1100|
|filter|1,406 / 193|1,904 / 193|68.10 → 70.84|11,439 → 11,603|27,064,878.38|418.4 / 1125|
|scramble|1,027 / 214|1,070 / 213|77.87 → 78.90|5,418 → 5,284|13,887,396.84|374.6 / 1078|
|alternator|608 / 180|732 / 180|97.25 → 99.94|3,052 → 3,133|9,349,266.18|187.8 / 998|
|channels|1,524 / 237|626 / 245|73.50 → 128.40|5,515 → 4,164|12,241,705.44|225.7 / 1030|

FPGAはULX3S 85K、速度グレード6、25 MHz、nextpnr seed 1で配置した。時間共有の5回路はBRAM・DSP各0。通常の共有フィルタはDP16KDを4個使用する。秒数は複数試験が稼動していた環境での実時間、RSSはGNU timeの子プロセス高水位。個別の合成・配置・パック時間とRSS、CPU証跡準備時間、TR-1umの各段階、従来のセル面積、Fmaxでの理論上限、25 MHzでの演算器受付上限を機械可読形式で収録した。[測定値](results.json) · [採用周期と拒否境界](boundaries.json)

|入力|演算依存による段数下限|各種類1器|各種類2器|直列の実スロット数|各種類1器のライブワード数|
|---|---:|---:|---:|---:|---:|
|mixer|1369|1369|1369|2|2|
|filter|2313|2314|2313|4|4|
|scramble|644|771|644|3|3|
|alternator|279|279|279|2|2|
|channels|265|266|265|3|4|

並列列は単位レイテンシの依存DAGを用いたスケジュール試算。検証済みの安全Qはいずれも直列受付間隔以上であり、並列化による外部処理レートの改善を確認できなかった。全5回路で既存の直列バインディングを採用した。並列回路の面積とFmaxは未測定。

事前固定した3入力は各32刺激を使用。2状態を別々に更新するdual_lane、入力で経路が分かれるquota_gate、起動からDATAとOEが変わるturnaroundについて、独立参照・公式APB・生成RTLを比較した。各例のフォルダに外部ピン比較と正式なdeployの証跡を保存した。[固定機械語と参照](../../tests/timing/shared_time) · [既存回帰の集計](regressions.json)


### 組み合わせ実装との比較

同じ機械語の組み合わせ実装は、mixer・フィルタで従来ABC経路を使った配置後見積りがそれぞれ1.41 MHz、1.81 MHzだった。今回再測定したchannelsは合成を完了し、配置後4.14 MHzで25 MHzの制約に違反した。alternatorは合成を完了したが配置配線180秒の予算を使い切った。scrambleはABC9の合成120秒で打ち切った。後者3入力の組み合わせTR-1umは各180秒で時間切れ。失敗の記録を含む個別の測定と以前の生ログへの参照は比較表を参照。[組み合わせ実装5件](combinational.json) · [従来共有回路の測定](../word-scheduling/results.json)

### 運用範囲

処理能力を求める際には、配置後Fmax、演算器の再受付間隔、公式BIOへ接続した周期の三つを比較する。例えばmixerでは、25 MHzで演算器だけを駆動した場合の上限は約18,235入力/秒。Q=1,371では公式BIOが次の待機に戻る前にスナップが発生する。証明したQ=16,384のシステムは約1,526入力/秒で動作する。入力ピンは元のBIOと共通の基準クロック・2段同期器で観測する。サンプルの間に完結する短パルスの検出は保証範囲外。分周の途中で設定が変わるホストや、他コアによる同じGPIOへの書き込みも対象外である。

指定起動手順での最初の空スナップと各機能スナップを含め、有限比較は8入力とも一致した。大規模5入力は各229,408 ACLK、追加3入力は各17,440 ACLKを観測した。公式APBの有限観測とは別に、成立した各L3の前提・証明義務を入力別のレポートに収録する。電源投入からのL4はUNKNOWN。ULX3Sは配置配線とビットストリーム生成まで、TR-1umは論理マッピングと論理証明までを検証した。物理ボード上の試験はNOT_TESTED。

フィルタの正式なdeployは418.35秒、最大1,151,592 KiBで完了した。144境界の公式退役対ワード更新と、144境界のデコード済み更新対共有回路を同じ機械語で検査した。エクスポート済みの二つのクエリを独立に再実行すると、それぞれ1.93秒、1.49秒で定義域SAT・不一致UNSATだった。この秒数はクエリの生成、機能回路の証明、起動の検査を含まない。8件の正式なdeployはいずれもL1・L2・L3 PASS、L4 UNKNOWN。[フィルタの証跡](filter/report.json) · [分割クエリのハッシュと実測値](filter/solver-results.json)

既存の回帰表にあるsample-deployの `strict` 欄は、タイミング証跡を与えずに従来の制約を要求した負の呼び出しを記録している。同じ入力に正式な時間契約と証跡を与えた起動比較は `cold` 欄で確認できる。[回帰結果](regressions.json)
