# 生成レポート索引

HTML・SVG・JSONは同じ入力の `bio2rtl spec` から生成した。ブラウザで閲覧するときはcloneしたディレクトリのreport.htmlを開く。詳細表に必要な条件は各レポートに記載している。

| 入力 | 注目する箇所 | HTML | 機能図 | 解析値 |
|---|---|---|---|---|
| PDM | 加算結果の下位語とキャリーの別々の保存 | [HTML](pulse_density_8bit/report.html) | [SVG](pulse_density_8bit/architecture.svg) | [JSON](pulse_density_8bit/report.json) |
| 飽和積算 | 分岐とキャリーの対応、上限値の選択 | [HTML](saturating_integrator_8bit/report.html) | [SVG](saturating_integrator_8bit/architecture.svg) | [JSON](saturating_integrator_8bit/report.json) |
| 積算器ヘッダー版 | Dabaoの観測可能な8出力 | [HTML](usb_integrator/report.html) | [SVG](usb_integrator/architecture.svg) | [JSON](usb_integrator/report.json) |
| シリアルメールボックス | 確定済みデータを送信から分離、MCUのPIO/DMA候補 | [HTML](serial_mailbox_8bit/report.html) | [SVG](serial_mailbox_8bit/architecture.svg) | [JSON](serial_mailbox_8bit/report.json) |
| Clock Divider | 計数エッジと位相 | [HTML](divider/report.html) | [SVG](divider/architecture.svg) | [JSON](divider/report.json) |
| I²C GPIO Expander | ポーリング、双方向端子、MCUの通信資源 | [HTML](i2c/report.html) | [SVG](i2c/architecture.svg) | [JSON](i2c/report.json) |
| counter_capture_8bit | 独立した計数と保存 | [HTML](counter_capture/report.html) | [SVG](counter_capture/architecture.svg) | [JSON](counter_capture/report.json) |
| position | 12ビットの双方向計数 | [HTML](position/report.html) | [SVG](position/architecture.svg) | [JSON](position/report.json) |
| watchdog | 終了条件と出力の共有 | [HTML](watchdog/report.html) | [SVG](watchdog/architecture.svg) | [JSON](watchdog/report.json) |
| contacts | 履歴による判定と周辺回路への割当て | [HTML](contacts/report.html) | [SVG](contacts/architecture.svg) | [JSON](contacts/report.json) |
| 非線形フィルタ | 4,076バイトの入力と演算・記憶コスト | [HTML](filter/report.html) | [SVG](filter/architecture.svg) | [JSON](filter/report.json) |
| paired_flags | 凍結入力の複数読取りとDATA/OEの公開 | [HTML](paired_flags/report.html) | [SVG](paired_flags/architecture.svg) | [JSON](paired_flags/report.json) |
