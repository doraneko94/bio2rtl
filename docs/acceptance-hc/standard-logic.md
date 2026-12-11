# 3.3 V標準ロジックの製品表

候補生成の入り口で、同じ論理の実装に使う製品とパッケージを決める。3.3 V対応のTI製HCのPDIPを優先する。東芝製のオープンドレイン品は端子の解放が要件となる接続に使う。複数レーンの共有クロック、クリア、選択線は製品データに従う。実装できる部分だけを使う候補には残余条件が付く。

| メーカーのデータシート | パッケージ | 機能モデルまたはゲート | 代表選定の対象となる既存モデル |
|---|---|---|---|
| [SN74HC393N](https://www.ti.com/lit/ds/symlink/sn74hc393.pdf) | PDIP-14 | binary_counter | SN74HC393, SN74LV393A |
| [SN74HC161N](https://www.ti.com/lit/ds/symlink/sn74hc161.pdf) | PDIP-16 | binary_counter | SN74HC161, SN74LV161A |
| [SN74HC163N](https://www.ti.com/lit/ds/symlink/sn74hc163.pdf) | PDIP-16 | synchronous_binary_counter | SN74HC163 |
| [SN74HC74N](https://www.ti.com/lit/ds/symlink/sn74hc74.pdf) | PDIP-14 | complementary_d_register | SN74HC74, SN74LVC1G74 |
| [SN74HC175N](https://www.ti.com/lit/ds/symlink/sn74hc175.pdf) | PDIP-16 | complementary_d_register | SN74HC175 |
| [CD74HC194E](https://www.ti.com/lit/ds/symlink/cd74hc194.pdf) | PDIP-16 | bidirectional_shift_register | CD74HC194 |
| [CD74HC85E](https://www.ti.com/lit/ds/symlink/cd74hc85.pdf) | PDIP-16 | cascaded_unsigned_compare | CD74HC85 |
| [CD74HC283E](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf) | PDIP-16 | binary_full_adder | CD74HC283 |
| [SN74HC273N](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf) | PDIP-20 | positive_d_register | SN74LV273A |
| [SN74HC595N](https://www.ti.com/lit/ds/symlink/sn74hc595.pdf) | PDIP-16 | shift_with_storage | SN74LV595A |
| [SN74HC165N](https://www.ti.com/lit/ds/symlink/sn74hc165.pdf) | PDIP-16 | parallel_load_serial_out | SN74HC165 |
| [SN74HC157N](https://www.ti.com/lit/ds/symlink/sn74hc157.pdf) | PDIP-16 | common_select_mux | SN74LV157A |
| [SN74HC00N](https://www.ti.com/lit/ds/symlink/sn74hc00.pdf) | PDIP-14 | NAND1 | SN74LVC00A |
| [SN74HC02N](https://www.ti.com/lit/ds/symlink/sn74hc02.pdf) | PDIP-14 | NOR1 | SN74LVC02A |
| [SN74HC04N](https://www.ti.com/lit/ds/symlink/sn74hc04.pdf) | PDIP-14 | inverter | SN74LVC04A, SN74LVC1G04 |
| [SN74HC08N](https://www.ti.com/lit/ds/symlink/sn74hc08.pdf) | PDIP-14 | AND1 | SN74LVC08A, SN74LVC1G08 |
| [SN74HC32N](https://www.ti.com/lit/ds/symlink/sn74hc32.pdf) | PDIP-14 | OR1 | SN74LVC32A |
| [SN74HC86N](https://www.ti.com/lit/ds/symlink/sn74hc86.pdf) | PDIP-14 | XOR1 | SN74LVC86A |
| [SN74HC139N](https://www.ti.com/lit/ds/symlink/sn74hc139.pdf) | PDIP-16 | active_low_decoder | SN74LVC139A |
| [SN74HC193N](https://www.ti.com/lit/ds/symlink/sn74hc193.pdf) | PDIP-16 | dual_clock_up_down_counter | 追加プロファイル |
| [SN74HC590AN](https://www.ti.com/lit/ds/symlink/sn74hc590a.pdf) | PDIP-16 | counter_with_capture | 追加プロファイル |
| [CD74HC123E](https://www.ti.com/lit/ds/symlink/cd74hc123.pdf) | PDIP-16 | retriggerable_one_shot | SN74LVC1G123 |
| [CD74HC688E](https://www.ti.com/lit/ds/symlink/cd74hc688.pdf) | PDIP-20 | active_low_equality_comparator | 追加プロファイル |
| [SN74HC125N](https://www.ti.com/lit/ds/symlink/sn74hc125.pdf) | PDIP-14 | tristate_buffer | SN74LVC1G125 |
| [TC74HC07AP](https://toshiba.semicon-storage.com/info/TC74HC07AP_datasheet_en_20140301.pdf?did=7456&prodName=TC74HC07AP) | PDIP-14 | open_drain_buffer | SN74LVC1G07 |
| [CD74HC7266E](https://www.ti.com/lit/ds/symlink/cd74hc7266.pdf) | PDIP-14 | プッシュプルXNOR×4 | SN74LVC1G386 |

## 適合条件

- HC393Nの独立2回路は立下り計数・非同期Highクリア。HC273Nは共通の立上りクロック・非同期Lowクリア。HC04Nはパッケージ内6回路のうち1回路でクリアを反転できる。未使用入力を固定する。[計数・保持デモ](../../examples/counter_capture_8bit/README.md)
- 3製品とも動作電源範囲は2～6 V。メーカーが記載した入力条件の例は、2 VでVIH最小1.5 V・VIL最大0.5 V、4.5 Vで3.15 V・1.35 V。HC273の出力Highは25 °C、4.5 V、−4 mAで最小3.98 V。これらの個別試験条件から3.3 Vでの駆動能力や最大周波数は算出しない。デモの3.3 Vでの入力立上り、カスケード遅延、保持、リセット解除、LED負荷は実基板の確認項目である。[393](https://www.ti.com/lit/ds/symlink/sn74hc393.pdf) · [273](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf) · [04](https://www.ti.com/lit/ds/symlink/sn74hc04.pdf)
- サンプリング用FFから後段へ所定時間で渡す構成は、クロックからQまでの遅延、セットアップ等の登録値を必要とする。HCに必要な3.3 Vの特性が未登録の場合、その経路で値を持つLV/LVCを候補に残し、構成の logic_family_exception に理由を保存する。プッシュプルのXNORを要求するカットにオープンドレイン品をそのまま置換しない。独自機能を持つ発振器・GPIOエキスパンダも従来どおり仕様別に比較する。
- 590ANは独立した計数クロックと保持クロックを持つ。カウンタ側のクリアは保持値まで消去しない。立下り計数と両状態クリアを要求するデモへの判定はINCOMPATIBLE。HC193Nには異なる2本の計数クロックと非同期ロードがあり、方向信号と1クロックのBIOからの配線は別途立証が必要。688Eは等値と出力極性・許可を比較するためのプロファイル。HC123Eのパルス幅は外付けR/Cと再トリガ条件に依存する。登録済みであることだけでは全体一致を与えない。
- 4060の内蔵発振器からのタップ選択とRC公差、4017のデコード出力系列とリセット位相については、汎用的な意味照合と接続検証が残る。この2製品の自動選定は未対応。[TI CD74HC4060](https://www.ti.com/product/CD74HC4060) · [TI CD74HC4017](https://www.ti.com/product/CD74HC4017)
