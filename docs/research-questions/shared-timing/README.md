# 時間等価な共有回路の証明境界

## 短いQuantumで失われる入力

`sampled::budget` は登録応答RAMを含む公式CPUの各後続PCへのエッジ数から、次のx20待機に到達する上界を求める。mixerはQ=1,371で演算器の再受付条件を満たすが、CPUの安全周期は3,920 ACLK。Q=1,370と1,371の有限APB観測では、次の機能スナップでコアが待機PCへ帰着していない。フィルタのQ=2,604と2,605、alternatorとchannelsのQ=512についても、観測時刻、PC、ステージング値、期待値を保存した。いずれも短周期の永久停止を意味しない。[拒否結果と反例](../../shared-timing/boundaries.json)

保守的な上界には、ゲートの解除と次の待機命令への進入位相が含まれる。より短い保証周期を探索するための問いは、RAMの応答状態、Quantum位相、分岐述語を結合した到達集合のうち、最悪退役経路が実際に到達可能かである。計算を並列化してもCPU側がスナップを逃す経路は解消しない。[周期計算](../../../tools/bio_reference/composition/sampled.rs) · [最小境界の設定と再現方法](../../shared-timing/README.md)

## 端子値と生存レジスタ

- `turnaround` の改修前の生成回路はACLK 34,223でOEが0、DATAが0x00010000であった。公式RTLの同時刻のDATAは0x00090000。駆動可能ピンだけへDATAをマスクしたことが最初の相違。時間等価モードは同期入力、ステージングDATA、公開DATA、公開OEを個別に扱う。[最初の不一致](turnaround-first.json) · [固定機械語と独立参照](../../../tests/timing/shared_time/listings/turnaround)
- `channels` では合法な旧状態x9=0x6b002200、入力0に対して、旧サンプル用の端子射影がx9の次値を0x00249693とした。退役列の次値は0xba249693、同じ転送のDATAとOEは一致した。共有時間回路用のカットはCPU状態対応が要求する全生存ワードを保持する。負例は中間切断を全て外したワード比較でも再現した。[具体的な状態と出力](channels-word.json) · [ワードカット](../../../src/word_updates/gpio/cuts.rs)

## 検証の上限

準備済みRAMの読み戻し、実効コアリセット、初回空スナップでのパッド状態、単独コアの所有、分周器の再開を含むホスト条件は個別の証明の前提である。任意の電源投入値を含むL4はUNKNOWN。ASICのクロックツリー・配置配線と基板の電気的条件は未検証。ULX3Sのタイミングは配置配線後の静的見積りで、実機試験はNOT_TESTED。[起動証明](../../../tools/bio_reference/composition/reset.rs) · [ミューテーションと反例](mutations.json)

次の例でdual_laneのミューテーションを再生できる。前提は同じ入力の正の証明済みdeployと、公式RTLから別途抽出する異なる分周値の証跡である。`out` は新規に用意するディレクトリを指定する。

```sh
cli=$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")
d=build/reproduce-shared-time
n=dual_lane
bash tests/timing/shared_time/run.sh "$cli" "$d/projection" "$BIO_SIM" \
  "docs/shared-timing/$n/program.dis" "docs/shared-timing/$n/project.toml" "$d/$n" "$BIO2RTL_PROOF_YOSYS"
bash tools/bio_reference/quantum_sampling/check.sh "$BIO_SIM" "$d/snap56" "$BIO2RTL_PROOF_YOSYS" 56
cp "docs/shared-timing/$n/program.dis" "$d/$n/evidence/program.dis"
python3 tests/timing/shared_time/negative.py "$(dirname "$cli")/examples/check-gpio-composition" \
  "$BIO2RTL_PROOF_YOSYS" "$d/$n/evidence" "$d/$n/deploy" "$d/snap56" "$d/mutants"
```

## 非線形演算の証明コスト

4,076バイト入力の待機から待機までを一度にビット展開した場合、公式CPUの命令列とワード更新の比較は1,089,430変数・2,965,830節になり、deploy全体の580秒枠で終了しなかった。分岐合流で得た144個のワードを双方に公開し、境界の両側の値を同時に比較できる。YosysのSMT出力を関数マクロとして展開する試行では、構文の読み込みだけで30秒の計測枠を超えた。同じ1状態上の各式を非循環の定義等式にしたクエリは、定義域SATと不一致UNSATを得た。[同じ状態を用いるワード証明](../../../tools/bio_reference/composition/word_boundary.rs) · [命令退役と合流点の証明](../../../tools/bio_reference/composition/main.rs)

別の義務として、デコード済みのワード更新から共有回路の演算入力までの一致を検査する。ソース順に選んだ146境界では、先行する各境界に独立した値を入れると後続の比較に反例が出た。実際のBIOにその独立入力は存在しない。この試行は512.88秒・最大761.5 MiBでUNSUPPORTEDとなった。境界をすべて外すSMT試行も60秒で時間切れとなった。再現入力は [filter/program.dis](../../shared-timing/filter/program.dis)。続く比較には、同じBIOの分岐合流点を優先した。[境界選択](../../../src/word_updates/gpio/sampled.rs) · [境界前の右辺・保存ビット・最終結果の比較](../../../tools/bio_reference/composition/transfer_cut.rs)

短いQの厳密な下限には、最長の命令経路を通るデータ条件と、それに続く待機命令RAMの位相が同時に到達可能かを調べる必要がある。今回の上界は各分岐を安全側に含む。次に調査する問いは「どの合流ワードを1組の境界にすれば相関を保持しつつ分岐ごとの実行時間を証明できるか」「スナップ位相と語の不変条件をどこで結合すると最悪経路の到達可能性を判定できるか」である。関連する検索語は *correlated cutpoints*, *word-level sequential equivalence*, *path-sensitive WCET*。

独立カットに対する失敗入力の値の一部を保存した。144個の制御フロー合流ワードを選んだ場合は、デコード済み転送・共有ワード回路のカット前の各右辺と最終出力を同時に比較できた。単独の比較では定義域SAT・不一致UNSAT、1.75秒・52,820 KiBだった。この比較の後に演算器への割り当て、レジスタの更新、端子帰納、起動の義務が続く。[失敗したカットの証跡](filter-independent-cuts.json)
