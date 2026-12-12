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
