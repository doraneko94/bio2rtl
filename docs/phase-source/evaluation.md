# 入力別の配線と選定結果

個数は電源監視、位相生成、発振に使うICを含む。共通クロック型と自立型のIC数は同じで、前者では外部クロック1本、後者では20 kΩと100 nFを使う。外部制御型の数字にはリセット・位相供給元を含まない。固定OEの有効端子を対象に、初期化済みサンプルで公開する。

|入力・選定レポート|回路図|外部制御型（基準→今回）|共通クロック型|自立型|先頭の条件付きMCU・モデル上の処理能力|
|---|---|---:|---:|---:|---|
|[travel](cases/travel/report.html)|[SVG](cases/travel/architecture.svg)|6 → 6|9|9|RP2040、361,445 sample/s|
|[credit](cases/credit/report.html)|[SVG](cases/credit/architecture.svg)|6 → 6|9|9|AVR32DA28、4,454 sample/s|
|[inventory](cases/inventory/report.html)|[SVG](cases/inventory/architecture.svg)|5 → 5|8|8|RP2040、270,880 sample/s|
|[serial_panel](cases/serial_panel/report.html)|[SVG](cases/serial_panel/architecture.svg)|4 → 4|8|8|RP2040、233,009 sample/s|
|[watchdog](cases/watchdog/report.html)|[SVG](cases/watchdog/architecture.svg)|— → 5|8|8|AVR32DA28、4,987 sample/s|
|[contacts](cases/contacts/report.html)|[SVG](cases/contacts/architecture.svg)|— → 5|8|8|AVR32DA28、11,111 sample/s|
|[interval_alarm](cases/interval_alarm/report.html)|[SVG](cases/interval_alarm/architecture.svg)|— → —|—|—|RP2040、232,558 sample/s|
|[dose_remaining](cases/dose_remaining/report.html)|[SVG](cases/dose_remaining/architecture.svg)|— → —|—|—|RP2040、186,625 sample/s|
|[pulse_peak](cases/pulse_peak/report.html)|[SVG](cases/pulse_peak/architecture.svg)|— → —|—|—|RP2040、184,615 sample/s|
|[bin_adjust](cases/bin_adjust/report.html)|[SVG](cases/bin_adjust/architecture.svg)|4 → 4|7|7|AVR32DA28、6,944 sample/s|
|[wire_tap](cases/wire_tap/report.html)|[SVG](cases/wire_tap/architecture.svg)|3 → 3|7|7|AVR32DA28、6,230 sample/s|
|[intermittent](cases/intermittent/report.html)|[SVG](cases/intermittent/architecture.svg)|— → 6|9|9|AVR32DA28、6,349 sample/s|
|[run_record](cases/run_record/report.html)|[SVG](cases/run_record/architecture.svg)|— → —|—|—|AVR32DA28、4,439 sample/s|

MCU欄は当該製品に選定済みのCPU・タイマサービスの条件付き見積もり。周辺回路がBIOを単独で処理できることや、実機でその上限に達することを認定する数値ではない。たとえば interval_alarm のRP2040案はPWMラップをCPUがポーリングする。割当済みの周辺回路、クロック、処理サイクル、RAM予約量、未割当のチャネル、候補から外れた製品は各レポートにある。PIO、キャプチャ、DMAの完全な自律連携について新しい認定は行っていない。

機械語のダイジェスト、部品数・部品表・番号付き端子、1周期の全スロット、SAT問題の大きさ、負例の反例、CLIの経過秒・ピークRSSを [results.json](results.json) に保存した。SATの入力には元の機械語から抽出したワード更新を使う。ソース・GPIOを理想位相信号だけで置き換えず、電源監視、シュミットゲートの全端子、RC接続、デコード端子を先に検証する。しきい値通過ごとにクロックが反転する条件下で20半周期後に元の離散状態へ戻り、周期中すべての位相から監視リセットでQ0に復帰する。HC595の保存クロックについてクリア中・解除直後・通常動作の論理を個別に検査する。その境界を介して、実際に接続したカウンタ・比較器・保持ICを元のワード転送に照合する。

残る部分配置の状態式、反例、再現コマンドは[未解決の更新順序](../research-questions/phase-source/README.md)にある。回帰試験の条件と内訳は[検証記録](regression.json)に保存した。
