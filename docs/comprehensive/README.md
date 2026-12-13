# 新規BIOの総合検証

15仕様から16個の機械語を作成した。二つの非線形フィルタは同じ外部インターフェースで演算段数が異なる。全16イメージで独立参照と生成サンプルRTLのDATA・OEが2種類の固定シードで一致した。公式APB試験、合成後の端子モデル、時間契約、ASICマッピング、Xschemの接続確認はそれぞれ独立に採点した。

| 評価時点 | 内容 |
|---|---|
| 基準 `40ec0ab` | 先に仕様・参照・刺激・機械語を固定した10仕様11イメージを評価。[初回実測](baseline.json) |
| 第1修正 `044dac0` | パッドの解放失敗とサンプルRTLの最初のOE不一致を修正。続いて `b05da53` で5本を固定。[追加5本の初回実測](holdout-first.json) |
| 生成器確定 `f6ade6c` | 機能回路にも残っていた部分クリアの誤認とXschemの別名端子を修正。全16本、新しい出力先、全機能回帰を再実行。[最終測定](results.json)・[既存回帰](regressions.json) |

下表のMCU列は、5製品中、条件付き候補または設計候補になった製品数。GPIOやSRAMが足りていても、動的なOEと読み返しの実装経路を評価できない場合は判断不能となる。専門IC列は機能照合の例で、今回の新規入力で9個以下の全体構成に認定した例は0件。各行のZIPには通常CLIのHTML・JSON・SVG、生成RTL、25 MHz制約のビットストリーム、ピン制約、ASICの構造Verilog・SPICE・Xschem回路図・マッピング結果を収録した。[部品構成と資源比較の全件](results.json)・[生成物のハッシュ](artifacts/index.json)

| 機械語・生成物 | バイト | 抽出した内部保持ビット¹ | 専門ICの部分候補の例 | MCU | 初回サンプルRTL／機能回路帰納 | 最終サンプルRTL／機能回路帰納 | 時間L1–L3／標準起動端子 | Xschem接続 |
|---|---:|---:|---|---:|---|---|---|---|
| [programmable_reload_timer](artifacts/programmable_reload_timer.zip) | 116 | 33 | 候補なし | 4 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [serial_limit_alarm](artifacts/serial_limit_alarm.zip) | 140 | 20 | SN74HC595N×1 | 4 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [signed_hysteresis](artifacts/signed_hysteresis.zip) | 112 | 2 | SN74HC02N×1 | 4 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [majority_history_5](artifacts/majority_history_5.zip) | 184 | 6 | SN74HC08N×1 | 5 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [dual_pulse_timestamp](artifacts/dual_pulse_timestamp.zip) | 268 | 66 | 候補なし | 4 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [serial_crc16](artifacts/serial_crc16.zip) | 148 | 34 | SN74HC157N×4、SN74HC273N×2 | 4 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [wide_signed_accumulator](artifacts/wide_signed_accumulator.zip) | 212 | 65 | 候補なし | 3 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [variable_shift_engine](artifacts/variable_shift_engine.zip) | 192 | 33 | 候補なし | 2 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [open_drain_handshake](artifacts/open_drain_handshake.zip) | 188 | 3 | SN74HC08N×1 | 0 | FAIL／FAIL | PASS／PASS | PASS／PASS | PASS |
| [dual_lane_nonlinear_filter](artifacts/dual_lane_nonlinear_filter.zip) | 312 | 64 | 候補なし | 2 | PASS／TIMEOUT | PASS／TIMEOUT | TIMEOUT／NOT_TESTED | TIMEOUT |
| [dual_lane_nonlinear_filter_long](artifacts/dual_lane_nonlinear_filter_long.zip) | 3832 | 64 | 候補なし | 2 | PASS／TIMEOUT | PASS／TIMEOUT | TIMEOUT／NOT_TESTED | TIMEOUT |
| [serial_limit_alarm_alt](artifacts/serial_limit_alarm_alt.zip) | 144 | 20 | SN74HC595N×1 | 4 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [wide_accumulator_alt](artifacts/wide_accumulator_alt.zip) | 224 | 65 | 候補なし | 3 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [open_drain_handshake_alt](artifacts/open_drain_handshake_alt.zip) | 192 | 4 | SN74HC08N×1 | 0 | PASS／FAIL | PASS／PASS | PASS／PASS | PASS |
| [reload_timer_12bit](artifacts/reload_timer_12bit.zip) | 128 | 13 | SN74HC04N×1 | 2 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |
| [majority_history_7](artifacts/majority_history_7.zip) | 136 | 41 | SN74HC02N×1 | 5 | PASS／PASS | PASS／PASS | PASS／PASS | PASS |

¹ 内部保持は履歴・一時的にまたぐレジスタを含む抽出器の見積もり。外部仕様が要求する最小記憶量とは区別する。公式APB、サンプルRTL、および選定レポートの生成を16件で確認した。2つのフィルタは、分割した共有演算器のサンプル契約でマッピングを検証した。上の「帰納」は組み合わせ版の機能回路全体に対する採点である。標準起動の厳密な再試験は14件とも規定の180秒内でL1–L3を完了した。先に他工程と一緒に実行して予算に達した試行も保存した。

## 合成・配置配線・証明の実測値

| 機械語 | 方式 | COMB | FF | BRAM | DSP | Fmax MHz | ASICセル | ASIC面積 µm² | 選定 秒 | FPGA 秒 | ASIC 秒 | マップ証明 秒 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| programmable_reload_timer | 組合せ | 213 | 74 | 0 | 0 | 123.05 | 486 | 1,684,102.76 | 0.92 | 22.83 | 7.75 | 3.82 |
| serial_limit_alarm | 組合せ | 40 | 58 | 0 | 0 | 222.17 | 204 | 774,793.94 | 0.42 | 19.92 | 7.78 | 2.57 |
| signed_hysteresis | 組合せ | 52 | 35 | 0 | 0 | 222.12 | 154 | 512,249.54 | 0.35 | 19.89 | 4.81 | 1.49 |
| majority_history_5 | 組合せ | 34 | 24 | 0 | 0 | 234.19 | 120 | 414,850.20 | 0.3 | 20.74 | 4.25 | 0.76 |
| dual_pulse_timestamp | 組合せ | 167 | 111 | 0 | 0 | 161.39 | 625 | 2,280,924.90 | 1.19 | 21.11 | 10.39 | 3.74 |
| serial_crc16 | 組合せ | 119 | 85 | 0 | 0 | 207.04 | 293 | 1,225,100.78 | 0.57 | 18.9 | 4.62 | 1.87 |
| wide_signed_accumulator | 組合せ | 448 | 121 | 0 | 0 | 83.0 | 1156 | 3,692,717.66 | 0.19 | 20.52 | 14.02 | 6.97 |
| variable_shift_engine | 組合せ | 1042 | 98 | 0 | 0 | 99.38 | 1070 | 3,996,384.00 | 0.05 | 7.71 | 3.14 | 1.55 |
| open_drain_handshake | 組合せ | 42 | 27 | 0 | 0 | 216.03 | 225 | 912,895.80 | 0.08 | 19.2 | 3.98 | 1.35 |
| dual_lane_nonlinear_filter | 組合せ | 1274 | 111 | 0 | 0 | 38.29 | TIMEOUT | — | 0.23 | 80.65 | 150.0 | — |
| dual_lane_nonlinear_filter | 共有 | 1954 | 402 | 0 | 0 | 88.13 | 6420 | 18,839,970.80 | 0.23 | 49.62 | 46.79 | 26.56 |
| dual_lane_nonlinear_filter_long | 組合せ | — | — | — | — | TIMEOUT | TIMEOUT | — | 0.75 | 180.01 | 150.0 | — |
| dual_lane_nonlinear_filter_long | 共有 | 2638 | 411 | 0 | 0 | 62.84 | 10791 | 28,012,316.86 | 0.75 | 112.25 | 97.66 | 49.65 |
| serial_limit_alarm_alt | 組合せ | 40 | 58 | 0 | 0 | 227.32 | 204 | 774,793.94 | 0.24 | 15.98 | 5.14 | 0.91 |
| wide_accumulator_alt | 組合せ | 614 | 121 | 0 | 0 | 79.16 | 1588 | 4,825,351.98 | 0.49 | 26.83 | 15.32 | 7.51 |
| open_drain_handshake_alt | 組合せ | 53 | 28 | 0 | 0 | 198.1 | 233 | 949,504.28 | 0.14 | 19.19 | 5.47 | 1.54 |
| reload_timer_12bit | 組合せ | 251 | 66 | 0 | 0 | 108.18 | 288 | 1,105,816.48 | 0.39 | 13.61 | 3.53 | 1.20 |
| majority_history_7 | 組合せ | 166 | 59 | 0 | 0 | 132.38 | 560 | 1,746,946.90 | 0.29 | 12.11 | 3.7 | 1.49 |

FPGAはULX3S 85K・25 MHz制約。Fmaxは配置配線後の静的解析値。単位はCOMB／FFが個、BRAMがDP16KD個、DSPがMULT18X18D個。表のASICはサンプル等価版の機能コア。TIMEOUT行の秒数は打切りまでの経過時間。マップ済みVerilogの証明時間、CPU・メモリ費用、各工程のピークRSS、部品別セル数、生成物のSHA-256は機械別JSONに記録した。[最終実測](results.json)

## 不一致と修正

- **オープンドレイン**。最初の機能RESETで公式BIOはBUSを解放し、状態出力GPIO16を有効のまま保った。基準版の生成RTLは両方を無効化した。OEの可変ビットへのクリアを、常時1のビットも含むワード全体のクリアとして抽出していた。ワードDAGの共通抽出箇所で全ビットをゼロにできる場合だけ全体クリアを認識するよう修正した。初回修正後も追加5本中の別実装で機能回路への変換に同じ反例が残った。最終版は2実装ともRTL・機能回路の帰納証明と、外部ピアの解放／Low駆動を含む合成後端子比較に通った。[単体テストと修正](../../src/word_updates/gpio/cuts.rs)・[失敗時のDATA/OE](failures.json)
- **Xschemの別名端子**。8ビット再ロードタイマのマップ済み回路は複数のOEポートを同じ論理で駆動する。以前の回路図では同じワイヤに別名のポートを重ね、Xschemの再出力で外部ポートが同一ネット名へ畳み込まれた。生成回路図に構造SPICEと同じ0 Vの接続源を使用し、端子名、順序、接続源の両端、電圧値を独立に照合した。再ロードタイマで486セル・2,708端子を照合した。[生成処理](../../src/routing/emit.rs)・[比較器](../../tests/practical/xschem.py)
- **ホストの資源解放**。サービスが解放を拒否した場合と、PDMワーカーが応答前に終了した場合を再現した。両デモとも割り当てられたホスト端子だけを入力へ戻し、解放成功まで予約番号を保持する。ワーカーの応答とjoinを確認し、異常をコンソールに返す。確保拒否・解放再試行・ワーカー切断を実際の配布ソースに対して検査した。[ホスト異常試験](../../tests/practical/stimulus.rs)・[独立ビルドのUF2ハッシュ](regressions.json)
- **測定手順**。短いフィルタでは、ACLK 1,280で刺激を変更した後、前回の結果を1,307で公開する有効な実行があった。最初の観測器は1,280で打ち切った。同じ未変更の公式ログを、次の解放1,536までの公開として再採点すると770サンプルすべてが一致した。広幅GPIO用ボードラッパーでも、元テンプレートの25 MHz指定をLPFへ引き継いで再配置した。両者とも生成アルゴリズムとは独立した評価側の修正である。[初回測定](baseline.json)・[試験コード](../../tests/comprehensive/)

## 評価条件と残件

- 各仕様のGPIO割り当て、同時イベントの優先順位、オーバーフロー、独立参照とシードを公開した。符号付き比較は旧ACTIVE両値×256、CRCは `123456789 → 0x29B1`、64ビット積算はロードで到達させた境界と全ページ、可変シフトはRV32の下位5ビットを検査した。2チャネル測定は更新前の12ビット時刻を取得する。4,096サンプル以上の幅は剰余値になる。実エッジの入力キャプチャを使うMCU設計には追加のサンプリング条件が必要になる。[外部仕様・再現コマンド](../../tests/comprehensive/README.md)
- アラームの両実装は公式APBで256閾値×256測定値を各々照合した。各分割は端子から8ビットを送って閾値を確定する。Q=512の一括試験が600秒で終了しなかった記録も保存した。Q=256の全組合せ、Q=512で旧状態を実入力から再構成した各シードの末尾257サンプル、Q=512の有限端子比較を別項目として記録した。
- 14イメージの時間証明は25 MHz・Q=512、入力同期2段、入力・出力スナップ、規定のホスト起動順序で実行した。実効取得は48,828.125回/秒。1 ACLKのスナップ間パルスでは、公式BIOの取得値と全端子公開が無刺激時と同じだった。安全な処理周期の十分値の前後も実行し、パーク状態を記録した。時刻が異なる入力を同一サンプルへ置き換える保証は含まない。標準外の手順でコアを先に起動すると、再ロードタイマのACLK 33,124でDATA/OEの相違を観測した。全16イメージのL4はUNKNOWN。サイクル等価deployは全16件でUNSUPPORTED。[取得時刻・起動・期限](results.json)・[最初の相違](failures.json)
- フィルタでは、組み合わせ版の全体SATと時間契約の証明に上限を設けた。長い版の組み合わせFPGA、両版の組み合わせASICはTIMEOUT。共有版ではそれぞれ15個の演算・経路・状態に関する分割義務を通過し、FPGAとASICの変換が完了した。短い版は146演算クロック・最短受付間隔148、長い版は1,202・1,204。長い版のQ=1,203は通常deployが拒否、1,204でサンプル版を生成した。この下限は共有データパスの受付条件で、公式BIOとの時間等価は未証明。Xschemでは両方の共有回路図を生成しシンボルを準備したが、SPICE再出力は各90秒でTIMEOUT。短小・複合・多倍長の14件は端子ごとの照合までPASS。WSLgで符号付きヒステリシス、2チャネル時刻計測、多倍長積算、大規模フィルタの実際の回路図を開いた。
- 再ロードタイマの論理値は8ビットだが、基準版と最終版の解析はいずれも32ビットのレジスタを保持し、HC161カスケードと再ロード信号を結線できていない。7標本多数決は履歴7ビットを認識した一方、可変個数の上界を3ビットに縮約できていない。2チャネル測定は共通時刻12ビットと独立した保持状態、64ビット積算は連動する32ビット2語として抽出した。RP2040の2チャネル測定では、CPU版2,295サイクル、PIO0のスナップとDMAを使う設計候補のサービス費用2,298サイクルを見積もった。DMAは計算を肩代わりしない。MCU実機速度は未測定。
- 新規11件の機械語変異に、到達可能な最初の相違サンプルとDATA/OEを記録した。加えて既存の時間変異13件、共有演算器変異9件、DIP端子と文書の変異7件、RP2040の実在しないDMAチャネル12と誤ったPIO受信元を検出した。間接分岐、範囲外命令アドレス0x1000、Quantum待機を持たないポーリング、時間証跡欠落は生成を拒否した。UNKNOWN、TIMEOUT、UNSUPPORTEDは成功件数に含めない。[反例と拒否時の診断](failures.json)
- 既定FCLKはXousのDabao設定で700 MHz。整数モードでは実行時FCLKから実現可能な分周値を選ぶ。700 MHz・Q=14,000で50 kHz（20 µs）を設定し、公式シミュレータでカウンタ26点、PDM286点を確認した。別の標準ホスト観測器では両者の最初の待機がACLK 33,246／33,258、最初の待機済みスナップが47,199。1 kHzのPDM試験73点ではTICK停止後も最後のHighを保持し、RESETまたはLEVEL=0の更新で消灯した。両UF2は独立したXousコピーで再ビルドした。DabaoでのFCLK、GPIOの電気特性、LED、ULX3S、ブレッドボードはNOT_TESTED。[公式FCLK設定](https://github.com/betrusted-io/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/libs/bao1x-api/src/offsets/dabao.rs#L31)・[公式の分周計算](https://github.com/betrusted-io/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/libs/bao1x-hal/src/bio_hw.rs#L298)・[実測記録](regressions.json)

## 既存機能の再試験

| 項目 | 今回の結果 |
|---|---|
| Rust全ターゲット・全feature／ホスト故障模擬 | 166合格／3合格 |
| 固定機能の認識・従来幅・独立有限列・割り当て | 29/29・28/29・29/29・13/29 |
| 固定レポート／初期化後証明 | 44/44／38/44（直接37＋フィルタの分割証明1） |
| MCU候補／複数資源／専門ICの位相源 | 40/44／36/44／18構成 |
| 従来12本のサンプルRTL／時間等価／起動端子比較 | 12/12／11/12／11/11 |
| 演算器共有・時間・起動／複数GPIO | L1–L3 8/8／6入力・負例13 |
| 既存性能検証デモ／カウンタ／直列PDM | 6機械語のIC選定／3 IC・574点／5 IC・2実装それぞれ65,536 TICK |
| TR-1um面積／従来ULX3S／I²C | 5回路10比較の差分ゼロ／2ビットストリームのSHA-256一致／全40条件の観測が従来JSONと一致 |
| 広幅・サイクル | 5回路の初期化・更新・読出しおよび負例。分周器・カウンタ同期2条件で公式CPU直接リプレイが各12系列一致 |

新規入力の合成後FPGA端子比較は各組み合わせ回路の先頭192サンプル、フィルタの共有実装は各16サンプル。ASICは任意のレジスタ状態に対するマッピング証明を別に実施した。既存I²Cの40条件にはACK不一致を再現する条件も含む。正規の通信速度の上限保証やハードウェア測定としては集計していない。[既存試験の実行結果](regressions.json)
