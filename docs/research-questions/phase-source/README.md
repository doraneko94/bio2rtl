# 複数状態の制御を閉じられなかった入力

評価条件は電源監視、時間源を含め9 IC以内、初期化後のサンプル単位の端子一致。各入力の機械語、全ワードDAG、採用した部分構成、未割当、通常CLIの計測とMCU候補は[評価表](../../phase-source/results.json)に対応する。以下の式は8ビット飽和を `sat`、同一サンプルで検出した立上りを `rise` と表記する。先に処理を打ち切った段階は、高水準の状態更新を実製品の制御端子付き転送へ束ねる段階。位相を増やすだけでは閉じない。

|入力・再現用機械語|状態更新と必要な順序|今回試した端子モデルと最初の失敗|具体的な反例|
|---|---|---|---|
|[dose_remaining](../../../tests/spec/acceptance/listings/dose_remaining.dis)|loadなら `q'=(input & 63)+9`、それ以外でriseと非ゼロなら `q'=q−1`。前回の値を公開|HC193の並列ロード自体は利用可能。既存の要求照合はロード時の各Dが一定であることを要求し、GPIOデータ加算と立上り履歴の同時捕捉を配線できない。HC283×2、HC193×2に取得・公開・比較・制御・時間源を加える案は未認定|0の次に0xc1を入力。次回に公開すべき値は10。同時に減算してしまう順序は9|
|[pulse_peak](../../../tests/spec/acceptance/listings/pulse_peak.dis)|入力がHighなら `t'=sat(t+1)`。Lowなら `peak'=max(t,peak), t'=0`|終端共有モデルは単一の終端フラグ出力を要求。2個のHC85による8ビット比較、選択付き保存とクリア、次回の公開を結ぶ番号付き経路が存在しない。加算→保存が必要な回路用の順序も適用できない|1,1,0で公開予定値は2。比較より先にクリアすると0|
|[interval_alarm](../../../tests/spec/acceptance/listings/interval_alarm.dis)|`next=sat(t+1)`。riseなら `saved'=next, t'=0`|計数と保持の部分回路を認識。HC590の独立ストレージだけでは飽和・加算後保存・計数のみクリア・1サンプル遅れの公開が揃わない。既存部分配置はHC157×2とHC273×1|0,0,4で公開予定値は3。加算前の2を保存すると不一致|
|[run_record](../../../tests/spec/phase-source/listings/run_record.dis)|Highの間は5ビット飽和計数。Lowで記録要求がある場合に旧計数を保存してカウンタをゼロに戻す|端子照合は計数＋独立した条件付き旧値保存＋クリアを一つの実装へ束ねられない。定数ロードだけのHC193では保存・公開を担当できない|初期状態から1,1,8で正しい記録値は2。先にカウンタをクリアすると0|

既存3入力の短い列は生成RTLで実行した。正解の列をすべて通し、順序を壊した期待値で最初の異なる公開を検出した。[再現スクリプト](../../../tests/spec/phase-source/order_witness.py)・[実行結果](ordering.json)

通常CLIの汎用資源探索カウンタは各入力1ノードであり、物理配線の全候補数を表さない。時間源の追加は完全なデータパス端子照合後にだけ実行し、1結線につき共通クロックとRCの2候補を調べる。これら4入力ではその入口に達した候補は0。9 IC以内の別解の不存在は未証明。移植先のサイズと動作速度を比較するには各入力の `after.mcu` にある資源とサービス速度を使う。

次の課題は、GPIO取得から旧値保存、飽和、クリア、公開までの偏順序を、記憶素子・比較器・制御端子のパッケージ共有を含めて少数のスロットへ割り付けられるかである。特に、制御条件の生成中に書換えられる値をどこに保持すべきか、同期ロードと非同期クリアを置換できる時間区間をどう証明するかが残る。検索語は *resource-constrained scheduling with conditional transfers*, *stateful macro-cell binding*, *old-value capture*, *bounded sequential technology mapping*。

## 参照実装

- [counter_ports::interface と dispatch](https://github.com/doraneko94/bio2rtl/blob/7b1b5a4e1b8fe8241862ba4ab9d9321a9c06d6ea/src/spec/counter_ports.rs)、[requests::identify](https://github.com/doraneko94/bio2rtl/blob/7b1b5a4e1b8fe8241862ba4ab9d9321a9c06d6ea/src/spec/counter_ports/requests.rs)
- [terminal::identify](https://github.com/doraneko94/bio2rtl/blob/7b1b5a4e1b8fe8241862ba4ab9d9321a9c06d6ea/src/spec/counter_ports/terminal.rs)、[history::identify](https://github.com/doraneko94/bio2rtl/blob/7b1b5a4e1b8fe8241862ba4ab9d9321a9c06d6ea/src/spec/shift_ports/history.rs)
- [位相結線の bind](https://github.com/doraneko94/bio2rtl/blob/7b1b5a4e1b8fe8241862ba4ab9d9321a9c06d6ea/src/spec/phase_source.rs)、[番号付き端子の独立検査](https://github.com/doraneko94/bio2rtl/blob/7b1b5a4e1b8fe8241862ba4ab9d9321a9c06d6ea/tests/spec/phase-source/prove.py)
