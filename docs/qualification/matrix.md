# 31イメージの最終評価

公式APBの列は連続した既定の刺激列。分割した全組合せ試験は別欄に記録した。各機能の未実施、未対応、打切りは個別のJSONに残した。全31本が同じ32 GPIO以内の機械語から出発する。実機は全行NOT_TESTED。

## 機能と検証

| 対象 | バイト | サンプル2シード | 公式APB連続 | 更新式全体SAT | 時間等価 | 番号付きIC数¹ | MCU候補/5 | Xschem再出力・端子 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| programmable_reload_timer | 116 | PASS | PASS | PASS | PASS（初期化後） | 3 | 4 | PASS |
| serial_limit_alarm | 140 | PASS | TIMEOUT | PASS | PASS（初期化後） | 5 | 4 | PASS |
| signed_hysteresis | 112 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| majority_history_5 | 184 | PASS | PASS | PASS | PASS（初期化後） | 0 | 5 | PASS |
| dual_pulse_timestamp | 268 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| serial_crc16 | 148 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| wide_signed_accumulator | 212 | PASS | PASS | PASS | PASS（初期化後） | 0 | 3 | PASS |
| variable_shift_engine | 192 | PASS | PASS | PASS | PASS（初期化後） | 0 | 2 | PASS |
| open_drain_handshake | 188 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| dual_lane_nonlinear_filter | 312 | PASS | PASS | TIMEOUT | PASS（標準起動） | 0 | 2 | PASS |
| dual_lane_nonlinear_filter_long | 3832 | PASS | PASS | TIMEOUT | PASS（標準起動） | 0 | 2 | PASS |
| serial_limit_alarm_alt | 144 | PASS | TIMEOUT | PASS | PASS（初期化後） | 5 | 4 | PASS |
| wide_accumulator_alt | 224 | PASS | PASS | PASS | PASS（初期化後） | 0 | 3 | PASS |
| open_drain_handshake_alt | 192 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| reload_timer_12bit | 128 | PASS | PASS | PASS | PASS（初期化後） | 4 | 2 | PASS |
| majority_history_7 | 136 | PASS | PASS | PASS | PASS（初期化後） | 0 | 5 | PASS |
| reload_timer_6bit | 116 | PASS | PASS | PASS | PASS（初期化後） | 4 | 4 | PASS |
| variable_limit_timer_10bit | 120 | PASS | PASS | PASS | PASS（初期化後） | 0 | 0 | PASS |
| rolling_population_9 | 132 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| rare_escape_counter | 108 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| latched_compare_4bit | 128 | PASS | PASS | PASS | PASS（初期化後） | 2 | 4 | PASS |
| serial_threshold_ge_8bit | 144 | PASS | TIMEOUT | PASS | PASS（初期化後） | 5 | 4 | PASS |
| dual_open_drain_exchange | 184 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| push_pull_turnaround | 196 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| dual_rotate_filter | 384 | PASS | PASS | TIMEOUT | PASS（標準起動） | 0 | 2 | PASS |
| dual_rotate_filter_long | 3200 | PASS | PASS | TIMEOUT | PASS（標準起動） | 0 | 2 | PASS |
| port_alias_fanout | 96 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| reload_timer_4bit_alt | 116 | PASS | PASS | PASS | PASS（初期化後） | 2 | 4 | PASS |
| rolling_population_6 | 120 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |
| serial_compare_reverse | 144 | PASS | TIMEOUT | PASS | PASS（初期化後） | 4 | 4 | PASS |
| dual_open_drain_exchange_alt | 196 | PASS | PASS | PASS | PASS（初期化後） | 0 | 4 | PASS |

¹ 今回追加した端子割り当てで検証した全体構成の数値はパッケージ数。0の場合にも部分割り当て・MCU設計案は結果JSONにある。厳密な実時間性能はUNKNOWN。

## 実際に生成した回路

| 対象 | ULX3S方式 | COMB | FF | BRAM/DSP | Fmax MHz | ASIC方式 | TR-1umセル | 面積 µm² |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| programmable_reload_timer | 組合せ | 111 | 50 | 0/0 | 154.15 | 組合せ | 486 | 1684102.76 |
| serial_limit_alarm | 組合せ | 40 | 58 | 0/0 | 222.17 | 組合せ | 204 | 774793.94 |
| signed_hysteresis | 組合せ | 52 | 35 | 0/0 | 222.12 | 組合せ | 154 | 512249.54 |
| majority_history_5 | 組合せ | 34 | 24 | 0/0 | 234.19 | 組合せ | 120 | 414850.2 |
| dual_pulse_timestamp | 組合せ | 167 | 111 | 0/0 | 161.39 | 組合せ | 625 | 2280924.9 |
| serial_crc16 | 組合せ | 119 | 85 | 0/0 | 207.04 | 組合せ | 293 | 1225100.78 |
| wide_signed_accumulator | 組合せ | 448 | 121 | 0/0 | 83.00 | 組合せ | 1156 | 3692717.66 |
| variable_shift_engine | 組合せ | 1042 | 98 | 0/0 | 99.38 | 組合せ | 1070 | 3996384.0 |
| open_drain_handshake | 組合せ | 42 | 27 | 0/0 | 216.03 | 組合せ | 225 | 912895.8 |
| dual_lane_nonlinear_filter | 組合せ | 1274 | 111 | 0/0 | 38.29 | 共有 | 6420 | 18839970.8 |
| dual_lane_nonlinear_filter_long | 共有 | 2638 | 411 | 0/0 | 62.84 | 共有 | 10791 | 28012316.86 |
| serial_limit_alarm_alt | 組合せ | 40 | 58 | 0/0 | 227.32 | 組合せ | 204 | 774793.94 |
| wide_accumulator_alt | 組合せ | 614 | 121 | 0/0 | 79.16 | 組合せ | 1588 | 4825351.98 |
| open_drain_handshake_alt | 組合せ | 53 | 28 | 0/0 | 198.10 | 組合せ | 233 | 949504.28 |
| reload_timer_12bit | 組合せ | 251 | 66 | 0/0 | 108.18 | 組合せ | 288 | 1105816.48 |
| majority_history_7 | 組合せ | 82 | 30 | 0/0 | 136.50 | 組合せ | 560 | 1746946.9 |
| reload_timer_6bit | 組合せ | 96 | 42 | 0/0 | 150.63 | 組合せ | 470 | 1606754.2 |
| variable_limit_timer_10bit | 組合せ | 71 | 76 | 0/0 | 228.89 | 組合せ | 535 | 1920380.2 |
| rolling_population_9 | 組合せ | 96 | 37 | 0/0 | 137.76 | 組合せ | 587 | 1861893.02 |
| rare_escape_counter | 組合せ | 56 | 36 | 0/0 | 203.96 | 組合せ | 448 | 1538445.08 |
| latched_compare_4bit | 組合せ | 40 | 38 | 0/0 | 243.13 | 組合せ | 149 | 540669.94 |
| serial_threshold_ge_8bit | 組合せ | 40 | 58 | 0/0 | 237.14 | 組合せ | 210 | 788134.0 |
| dual_open_drain_exchange | 組合せ | 42 | 35 | 0/0 | 232.40 | 組合せ | 247 | 1023553.82 |
| push_pull_turnaround | 組合せ | 40 | 29 | 0/0 | 230.89 | 組合せ | 228 | 933165.68 |
| dual_rotate_filter | 組合せ | 989 | 111 | 0/0 | 39.86 | 共有 | 5102 | 15229152.72 |
| dual_rotate_filter_long | 共有 | 2920 | 346 | 0/0 | 66.69 | 共有 | 9404 | 24282001.64 |
| port_alias_fanout | 組合せ | 35 | 24 | 0/0 | 231.43 | 組合せ | 104 | 410493.24 |
| reload_timer_4bit_alt | 組合せ | 55 | 34 | 0/0 | 239.01 | 組合せ | 500 | 1618366.5 |
| rolling_population_6 | 組合せ | 44 | 30 | 0/0 | 250.00 | 組合せ | 133 | 507391.78 |
| serial_compare_reverse | 組合せ | 40 | 58 | 0/0 | 247.59 | 組合せ | 212 | 791777.32 |
| dual_open_drain_exchange_alt | 組合せ | 62 | 40 | 0/0 | 207.30 | 組合せ | 268 | 1114142.28 |

配置制約は25 MHz。Fmaxは配線後の見積り。1回の入力処理には設定されたQuantum周期が必要となる。組合せ版が打ち切られたフィルタは共有版の実測値を掲載した。

## 値域縮約と物理資源

| 対象 | 計数等の状態幅¹（前→後） | COMB（前→後） | FF（前→後） | 簡約版ASICセル（前→後） | 簡約版ASIC面積 µm²（前→後） |
| --- | --- | --- | --- | --- | --- |
| programmable_reload_timer | 32 → 8 | 213 → 111 | 74 → 50 | 663 → 400 | 2491310.98 → 1648977.9 |
| reload_timer_12bit | 12 → 12 | 251 → 251 | 66 → 66 | 473 → 473 | 1927597.98 → 1927597.98 |
| reload_timer_6bit | 32 → 6 | 170 → 96 | 68 → 42 | 643 → 359 | 2406675.78 → 1496133.74 |
| variable_limit_timer_10bit | 32 → 10 | 93 → 71 | 98 → 76 | 714 → 455 | 2731231.74 → 1897562.5 |
| rare_escape_counter | 32 → 9 | 90 → 56 | 59 → 36 | 625 → 399 | 2345653.3 → 1594822.64 |
| majority_history_7 | 32 → 3 | 166 → 82 | 59 → 30 | 721 → 323 | 2525008.56 → 1344134.68 |
| rolling_population_9 | 32 → 4 | 176 → 96 | 65 → 37 | 756 → 375 | 2654527.96 → 1525624.6 |
| reload_timer_4bit_alt | 32 → 4 | 155 → 55 | 62 → 34 | 669 → 332 | 2411001.44 → 1372580.12 |
| rolling_population_6 | 3 → 3 | 44 → 44 | 30 → 30 | 297 → 297 | 1289885.52 → 1289885.52 |

¹ 状態幅とFPGA資源の前値は既存・開発入力では基準コミット、追加4入力では初回評価を使用した。ASICの前値は全行で同一の基準コンパイラによる `word_implementation="simplified"`。公開レジスタ、エッジ履歴、同期器を含む回路全体のFFは計数幅と分けた。

## 追加4入力の初回

| 入力 | 初回の内部保持幅（レジスタ順） | 初回の更新式SAT | 初回の接続済みIC | 最終更新式SAT | 最終IC |
| --- | --- | --- | --- | --- | --- |
| reload_timer_4bit_alt | 1, 32 | PASS | 0 | PASS | 2 |
| rolling_population_6 | 1, 6, 3 | FAIL | 0 | PASS | 0 |
| serial_compare_reverse | 3, 8, 8, 1 | PASS | 4 | PASS | 4 |
| dual_open_drain_exchange_alt | 3, 2, 2 | PASS | 0 | PASS | 0 |
