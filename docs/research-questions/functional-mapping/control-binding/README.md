# サンプル更新を少数の専用ICへ接続できない場合

評価単位は機械語から得た次状態と有効な出力端子。9パッケージは探索の上限で、これを超えることの下界証明は実施していない。以下の式は独立参照から取り出した最小の問題。実際に照合したMUX式、状態ワード、束縛ネット、候補、探索数、実行時間・RSSは [入力別比較](../../../control-mapping/comparison.json) の各入力の `after` にある。パッケージ候補の不在と、BIOの次状態そのものの未解析を区別する。

| 再現入力・最初に成立しない段階 | 原式と期待する構成 | 実際の結果・反例 | 次に調べる問い |
|---|---|---|---|
| [travel](../../../../tests/spec/sample-route/travel.S)・イベントから物理クロックへの変換 | `(q+up-down) mod 512`。同期サンプルごとに加減する。計数本体はHC193×3 | 単位増減と同時保持をROBDDで照合。UPを2サンプルHighのままにするとBIOは2回加算する。端子直結では立上りは最大1回。両要求が同時ならBIOは保持する。カスケードの部分案まで | 両要求を同時に受理して相殺し、受理したサンプルごとにちょうど1個の非重複パルスを供給できる同期インターフェースの最小条件は何か |
| [dose_remaining](../../../../tests/spec/acceptance/dose_remaining.S)・制御端子への割り当て | `load ? x[5:0]+9 : rising && q!=0 ? q-1 : q`。7ビット保持、8出力 | HC193×2の部分案。直接Qバスだけを要求する現在の照合では固定ゼロ出力を含むバスも外れる。ロード加算とゼロ抑止の両方が必要。q=0で素通しの減算クロックを入れると127に周回する | 定数上位出力と小規模なロード演算を独立に照合し、非同期ロード解除から計数までの窓をどう保証するか |
| [credit](../../../../tests/spec/sample-route/credit.S)・ロードとレベル要求からのイベント生成 | `refill ? 45 : request && q!=0 ? q-1 : q`。6ビット | HC193×2の部分案。refillとrequestが同時なら45。refill解除後にrequestをHighに保持しても、直接接続したクロックはBIOの連続減算を再現できない | 設定値ロード、ゼロ検出、レベル要求を共通の受理回路にできるか |
| [pulse_peak](../../../../tests/spec/acceptance/pulse_peak.S)・複数状態と帰還の接続 | Highの間 `count=min(count+1,255)`。Lowで `peak=max(peak,old_count)` と同時にcountをクリア | 8ビット計時と最大値保持の式を照合。countに直接Qバスを接続する方法は、peakだけを公開する出力を実現しない。clear後に比較すると終了直前の幅を失う | 比較器、保存イネーブル、カウンタクリアを単一観測境界に対してどう配置・検証するか |
| [interval_alarm](../../../../tests/spec/acceptance/interval_alarm.S)・終端イベントと旧値保存 | 毎サンプル t=min(q+1,255)。境界で t を保存して q をゼロにする | 8ビット飽和計数、保持を抽出。独立した保存クロックを持つICでも、境界が同じ時刻の計数・クリア・公開順序までは成立しない | インクリメント後・クリア前の値を保存できるタイマ製品のモデルをどう追加するか |
| [contacts](../../../../tests/spec/acceptance/contacts.S)、[delimiter](../../../../tests/spec/acceptance/delimiter.S)・履歴と判定の接続 | 過去4ビットと現在入力の5サンプル安定判定、または過去6ビットと現在入力の7ビットパターン判定 | 履歴段にHC194×1/×2。contactsは履歴の全ゼロ・全1と以前の判定出力も必要。シフトだけでは出力値を決定できない。両者ともサンプル時間源が必要 | 履歴のQ、現在入力、述語と出力保持を同一サンプルに整合させられるか |
| [watchdog](../../../../tests/spec/acceptance/watchdog.S)・比較結果の帰還と公開 | `pet ? 0 : min(q+1,23)`。公開値は `q_next==23` | 5ビット計数と比較の切出し。q=23で通常のバイナリカウンタを動かすと次の出力が落ちる。出力は5個のQ端子とは異なる単一の比較結果 | 非2累乗の終端検出を、計数禁止と公開の両方に再利用できるか |
| [window_trip](../../../../tests/spec/acceptance/window_trip.S)、[lane_interlock](../../../../tests/spec/acceptance/lane_interlock.S)・複合機能の境界 | 前者は異なる上限・下限を使った状態保持。後者は優先順位付きの相互排他出力 | 比較、条件、保持の下位グラフに残る。等幅の計数器や送信器を代入すると保持中の出力が変わる。少数ICの製品境界未確定 | 状態依存の比較とセット/リセット条件をまとめて検査する候補を生成できるか |
| [mixer](../../../../tests/spec/acceptance/mixer.S)・ワード演算の規模 | 加算・固定シフト・XORを含む32ビット帰還。3,940バイト | ワード転送とサンプルRTLあり。直接対応する小規模専用ICがライブラリにない。今回のULX3S合成はWasmのスタック枯渇で停止。過去の別経路は25 MHz未達。TR-1umと全体帰納証明は予算内に完了しない | 専用ICのハイスループット演算器として照合する実用的な製品があるか。FPGA・MCUの評価は別に保持 |

## 探索と証明の再現

`bio2rtl spec tests/spec/sample-route/listings/travel.dis -o build/travel` で9ビットの次状態、パッケージ比較、残った条件を生成する。`python3 tests/spec/control-mapping/action_negatives.py build/travel/report.json /path/to/yosys build/travel-mutants` では、独立した両要求の同時成立で加算・減算をそれぞれ優先した2変異と、方向を交換した変異の反例を保存する。

演算照合は最大48ノードのコーンから最大8個のBoolean候補を試す。両要求の順序付き対は最大56通り。BDD予算は160,000ノード。全ビット照合に合格した組を採用する。物理ポートを照合する境界では、既存の履歴レジスタが生成する立上りとGPIO支持集合から制御端子候補を作り、実際に観測される出力とOEを比較する。報告中の `legacy_allocation_nodes` は従来の離散資源探索が訪れた節点数で、BDD照合の試行回数は別計測していない。`transfer_bdd_nodes` は転送解析の統計値。ワードDAG経路にその統計がない場合はnullを記録した。実測時間はCLI全体、RSSはその子プロセスのピーク。

実装箇所は [Match::request_pair / tree](https://github.com/doraneko94/bio2rtl/blob/6d8b069fb8c201b9bbcc995a3b680886519eeb1a/src/spec/functional/actions.rs)、[counter_ports::interface / bind](https://github.com/doraneko94/bio2rtl/blob/b2750a28ed012306d1a423032b064fb7a7143eb7/src/spec/counter_ports.rs)、[shift_ports::match_ports / bind](https://github.com/doraneko94/bio2rtl/blob/b2750a28ed012306d1a423032b064fb7a7143eb7/src/spec/shift_ports.rs)。調査語は sampled-to-event refinement、hazard-free clock steering、stateful macro mapping、Moore output retiming、synchronous control extraction。

### 固定後に開封した入力

- [inventory](../../../../tests/spec/control-mapping/inventory.S) は2本のレベル要求、同時相殺、37の優先ロードを持つ。HC193×2のデータ経路を照合できる。ロード中に両要求を入れた次状態は37。2本のGPIOを直接クロックへ接続した回路には、この更新規則を実装する回路が残る。
- [expiry](../../../../tests/spec/control-mapping/expiry.S) は5ビット値を可変ロードし、通常時は2を減じてゼロで止め、空フラグを同時に公開する。5ビットの条件付き減算とロードの優先MUXが残る。1から減算した期待出力は空フラグ付きの0。単位減算を1回行う製品の比較だけでは、2から1回の要求で0になる動作を説明できない。
- [serial_panel](../../../../tests/spec/control-mapping/serial_panel.S) はシフト許可と独立した保持要求を同時に受ける。期待する保存値はシフト前の6ビット。実測した切出しは6ビットのシフトと保持。HC194×2は前者の部分案。サンプル継続中のレベル要求と独立した旧値公開を物理クロックへ落とす境界が残る。
- [window_sum](../../../../tests/spec/control-mapping/window_sum.S) は4回目の許可で現在入力を含む和を保存して再始動する。8ビット加算、2ビット計数、8ビット保存を切り出せる。加数が1とは限らず、単位増加カウンタで加算器を置換できない。必要なのは加算結果、計数境界、保存とクリアの順序を共有する実装。いずれも通常CLIでは条件付きMCU案を評価できる。
