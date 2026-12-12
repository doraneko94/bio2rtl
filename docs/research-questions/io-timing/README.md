# 未解決の時間・制御接続

再現には[時間等価の実行手順](../../io-timing/README.md)を使う。時間条件を持つ初期化後の構成、小規模ICの論理構成、起動からの物理端子一致を個別に評価した。

## 起動から証明境界への到達性

`trace_sampled` は公式コアの次の実行PC、待機、同期器、マスク、実行に必要な汎用レジスタと外部端子を観測する。既存12入力のうち変換できた11入力は、Q=16384で1024 ACLKだけ初期化すると、観測開始時にまだ初期公開バンクが一致しなかった。準備を1周期延ばす独立試験では8入力で32周期一致したが、interval_alarm、watchdog、window_trip は最初のtickでlive wordが予測された初期値と異なった。1周期余分に実行するとアイドル入力でも状態が変化し得るので、同一初期関係への到達はこれでは証明できない。どのロード・入力・位相の組み合わせで関係に到達できるかは未確定。次の課題は、初回待機からの入出力バンクと状態を時相ごとに結合して、仮定した初期関係の到達可能性を証明すること。入力を変えたり失敗を削除したりせず両観測を保存した。[公式APB観測器](../../../tests/spec/io-time/witness.cpp)・[結果と最初の不一致](../../io-timing/timing.json)

## 締切と計算予算

同じpositionにQ=64を設定すると、`sampled::finish` は全経路での待機復帰を90 ACLK以内としか証明できず、strict deployは拒否する。この診断は全実行で締切を超すという意味を持たない。反例の再生はposition用プロジェクトの `quantum_divider_raw` を4194304とし、Q=64の公式周辺証跡を再生成する。[結合・締切判定](https://github.com/doraneko94/bio2rtl/blob/fb544f799f032c40a14ed84584517bb912697b50/tools/bio_reference/composition/sampled.rs)

3,940バイトのmixerでは周回内の978命令位置と分岐を抽出した。期待する結果は入力取得と次周期の公開を結合したRTL。120秒・3入力並行の評価では `sampled_logic/map/source.v` と `mapped.v` まで生成したが、`emit.ys` が大規模なVerilogを読み返す途中で打切りとなり、最後の `mapped.json` と時間証明に到達しなかった。CPUだけの各PCの証明は実行済み。変換時間切れのため締切違反の反例は得られていない。分割した設計の階層を保持したまま、同じレジスタ対応と端子公開を検証できるかが研究課題である。[入力](../../../tests/spec/acceptance/listings/mixer.dis)・[マッピング処理](https://github.com/doraneko94/bio2rtl/blob/fb544f799f032c40a14ed84584517bb912697b50/src/word_updates/gpio/sampled.rs)

## 状態間の順序と少数のHCパッケージ

以下は9個上限で全体構成の得られなかった例である。BDDで同一レジスタの更新と出力バスを照合した後、計数器・保持バンク・デコーダへの直接結線を試した。可変ロード値の演算、旧値の別状態への書込み、終端比較の再利用が必要な回路は `counter_ports::interface` または `shift_ports::storage::identify` の全端子照合で止まる。独立の部分セルは通常レポートに残る。以下の小さな式は刺激とフィードバックを保った再現用IR。論理ゲートによる全探索や最小パッケージ数の証明は実施していない。

| 入力・最小の更新 | 期待する外部動作と失敗例 | 最初に必要になる結線 | BDDノード数 |
|---|---|---|---:|
| [dose_remaining](../../../tests/spec/acceptance/dose_remaining.S)　`load ? (x&63)+9 : rise && q!=0 ? q−1 : q` | xの下位が63でロードすると72。定数ロードや下位線の直結では値が違う | 並列ロード前の加算、立上り履歴、ロード優先、ゼロ検出 | 7,041 |
| [pulse_peak](../../../tests/spec/acceptance/pulse_peak.S)　Lowで `peak'=max(peak,q); q'=0` | q=3、peak=1なら保持値3。先にクリアすると1または0 | 比較・保存時にクリア前のqを渡し、次の入力までにクリア | 20,927 |
| [interval_alarm](../../../tests/spec/acceptance/interval_alarm.S)　`t=min(q+1,255); (latch,q)'=edge?(t,0):(latch,t)` | q=4の測定終了で5を記録。加算前の取り込みは4 | 増加後の値をラッチし、公開レジスタとは別にクリア | 7,066 |
| [contacts](../../../tests/spec/acceptance/contacts.S)　`u=((hist<<1)&30)\|bit; value'=u==31?1:u==0?0:value` | 旧履歴15、現入力1でHigh。旧履歴だけの比較では更新が1周期遅れる | シフト後の全一致・全不一致を別の保持回路へ戻す | 699 |
| [watchdog](../../../tests/spec/acceptance/watchdog.S)　`q'=pet?0:min(q+1,23); out'=q'==23` | q=22、pet=0で今回の更新が出力に反映される。旧端点比較の直結では遅れる | 終端比較を停止制御と次の公開用に正しい位相で共有 | 6,245 |

ここでのノード数は入力から作ったワード転送BDDの記録値。従来の資源探索の訪問数は各1、上限256。これは位相・結線案の総数ではない。各入力のCLI実行時間、RSS、選定結果は[実測データ](../../io-timing/selection.json)に収録した。次に調べるべき問いは、旧値・更新後の値・公開の3境界をもつ状態転送を、データシートの優先順位、セットアップ、ホールド制約付きのマクロセルへ、外部観測を変えず割り当てる方法である。[計数器照合](https://github.com/doraneko94/bio2rtl/blob/55a60e32273010c46e2cb6a59910c94fbcdd9068/src/spec/counter_ports.rs)・[独立保存の照合](https://github.com/doraneko94/bio2rtl/blob/55a60e32273010c46e2cb6a59910c94fbcdd9068/src/spec/shift_ports/storage.rs)

外部に非重複位相の供給源がない基板では、今回の4構成のパッケージ数だけで動作しない。位相源と3.3 Vでの上限遅延、クロックのスキュー、入力パルスのアパーチャを確定してからタイミング余裕を評価する。複数GPIO読取り、1周期に複数の別公開、異周波数・異位相のクロック変換も現段階の厳密経路の対象外である。
