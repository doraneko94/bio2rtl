# 入力別の独立試験

保持は回復した内部状態の可変ビット数。専用IC列は先頭の部分配置案。全体での動作を確認した製品は各行のJSONで区別する。MCU欄は条件付き実装案のみ。全製品の資源、未確認条件、処理速度の根拠は [結果JSON](results.json) に収録した。

| 入力と固定仕様 | バイト | 保持bit | GPIO数 | 抽出した機能・部分式の例 | 専用IC部分案 | 条件付きMCU | ULX3S COMB/FF・Fmax MHz | TR-1um セル・面積 µm² |
|---|---:|---:|---:|---|---|---|---|---|
| [batch_meter](../../tests/spec/acceptance/listings/batch_meter.dis) 有効時の16ビット積算・優先クリア | 120 | 17 | 19 | both, logic_table | SN74HC04N×1 | RP2040, RP2350A | 82/54・250.8 | 287・1,126,718.62 |
| [position](../../tests/spec/acceptance/listings/position.dis) 方向付き12ビット位置計数 | 112 | 13 | 14 | enabled_register(12) | LTC6900×1 + SN74LV161A×1 + SN74LV273A×1 | RP2040, RP2350A | 110/56・208.9 | 280・1,004,823.90 |
| [dose_remaining](../../tests/spec/acceptance/listings/dose_remaining.dis) 外部ロードとゼロ停止の残量計数 | 104 | 33 | 16 | qualified_event(1) | SN74HC08N×1 | RP2040, RP2350A | 222/72・186.0 | 506・1,707,796.86 |
| [pulse_peak](../../tests/spec/acceptance/listings/pulse_peak.dis) パルス幅の最大値保持 | 92 | 64 | 9 | qualified_event(1) | SN74HC02N×1 | RP2040, RP2350A | 164/89・176.2 | 730・2,470,133.40 |
| [interval_alarm](../../tests/spec/acceptance/listings/interval_alarm.dis) パルス間隔の飽和計時と結果保持 | 96 | 41 | 9 | saturating_counter(8), enabled_register(8) | SN74HC157N×2 + SN74HC273N×1 | RP2040, RP2350A | 230/74・175.9 | 400・1,459,957.20 |
| [serializer](../../tests/spec/acceptance/listings/serializer.dis) 16ビット並列ロードと直列送信 | 112 | 17 | 9 | both, logic_table | SN74HC08N×1 | RP2040, RP2350A | 45/49・271.0 | 178・718,478.98 |
| [delimiter](../../tests/spec/acceptance/listings/delimiter.dis) 7サンプルの区切りパターン検出 | 80 | 6 | 2 | serial_shift(6), eq(1) | SN74HC595N×1 | AVR32DA28, STM32G031K8, RP2040, RP2350A | 41/25・254.3 | 131・439,364.36 |
| [contacts](../../tests/spec/acceptance/listings/contacts.dis) 連続5サンプルによる接点判定 | 96 | 5 | 2 | serial_shift(4), select(1) | SN74HC595N×1 | AVR32DA28, STM32G031K8, RP2040, RP2350A | 33/23・280.9 | 122・416,772.02 |
| [window_trip](../../tests/spec/acceptance/listings/window_trip.dis) 2組のしきい値によるトリップ保持 | 100 | 1 | 9 | select(1) | SN74HC02N×1 | RP2040, RP2350A | 86/34・213.6 | 196・613,893.16 |
| [watchdog](../../tests/spec/acceptance/listings/watchdog.dis) 再始動可能な23サンプル監視 | 92 | 32 | 2 | eq(1), qualified_event(1) | SN74HC08N×1 | AVR32DA28, STM32G031K8, RP2040, RP2350A | 175/51・119.6 | 421・1,344,654.26 |
| [lane_interlock](../../tests/spec/acceptance/listings/lane_interlock.dis) 2入力の優先権と相互排他 | 88 | 2 | 5 | qualified_event(1) | SN74HC08N×1 | AVR32DA28, STM32G031K8, RP2040, RP2350A | 34/25・281.5 | 120・429,310.80 |
| [mixer](../../tests/spec/acceptance/listings/mixer.dis) 194段の32ビット帰還演算・下位16ビット公開 | 3940 | 32 | 24 | add, and, literal | なし | RP2040, RP2350A | 未達 | TIMEOUT |
| [parity_reserve](../../tests/spec/acceptance/listings/parity_reserve.dis) 4入力の奇数パリティ | 76 | 0 | 5 | both | SN74HC08N×1 | AVR32DA28, STM32G031K8, RP2040, RP2350A | 28/25・309.2 | 103・370,109.98 |
| [activity_reserve](../../tests/spec/acceptance/listings/activity_reserve.dis) 入力変化後の5サンプル表示 | 84 | 40 | 9 | ne(1), qualified_event(1) | SN74HC08N×1 | RP2040, RP2350A | 188/73・117.9 | 553・1,757,263.38 |
| [alarm_reserve](../../tests/spec/acceptance/listings/alarm_reserve.dis) 二重検出の履歴保持と確認解除 | 76 | 1 | 4 | eq(1), select(1) | SN74HC32N×1 | AVR32DA28, STM32G031K8, RP2040, RP2350A | 28/23・327.0 | 113・389,703.78 |

末尾の3入力は予備試験。固定12本の分母には含めない。Fmaxは25 MHz制約での配置配線の推定値。試験は全対象で初期化後のサンプルを整列し、端子の値と出力許可の両方を観測した。

## 時間・メモリ

| 入力 | CLI 秒 / MiB | 中間値ピーク B（RP2040モデル） | 推定上限 sample/s（同モデル） | FPGA合成・配置配線・pack 秒 | TR-1um 秒 |
|---|---:|---:|---:|---|---:|
| batch_meter | 0.03 / 20.4 | 24 | 152866 | 2.12 / 3.41 / 3.13 | 3.07 |
| position | 0.04 / 21.8 | 24 | 173661 | 1.66 / 3.05 / 3.21 | 2.62 |
| dose_remaining | 0.06 / 25.3 | 24 | 186625 | 1.13 / 3.19 / 2.65 | 3.31 |
| pulse_peak | 0.05 / 21.9 | 20 | 184615 | 1.47 / 2.86 / 2.57 | 3.63 |
| interval_alarm | 0.06 / 25.0 | 20 | 232558 | 1.42 / 2.73 / 2.36 | 2.64 |
| serializer | 0.03 / 19.0 | 24 | 181818 | 1.25 / 2.41 / 3.07 | 1.71 |
| delimiter | 0.02 / 18.7 | 12 | 324324 | 1.4 / 2.99 / 2.81 | 0.97 |
| contacts | 0.02 / 19.3 | 20 | 361445 | 1.32 / 2.51 / 2.73 | 1.48 |
| window_trip | 0.02 / 20.8 | 20 | 159786 | 1.51 / 2.96 / 3.45 | 1.75 |
| watchdog | 0.02 / 19.3 | 16 | 240000 | 1.44 / 3.06 / 2.78 | 2.46 |
| lane_interlock | 0.02 / 19.8 | 28 | 497925 | 1.37 / 2.81 / 3.18 | 1.26 |
| mixer | 21.21 / 1322.9 | 12 | 8060 | 7.28 | 59.18 |
| parity_reserve | 0.02 / 18.3 | 12 | 677966 | 1.41 / 2.17 / 2.45 | 1.10 |
| activity_reserve | 0.06 / 24.8 | 20 | 259179 | 3.03 / 4.83 / 3.2 | 2.45 |
| alarm_reserve | 0.02 / 19.0 | 12 | 816326 | 1.31 / 2.51 / 2.37 | 1.31 |

時間とRSSは各プロセスの観測値で、OSキャッシュと他のジョブの影響を受ける。FPGA各段階のピークRSSもJSONに記載した。
