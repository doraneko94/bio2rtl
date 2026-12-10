# WS2812B 24ビットGRB送信

1要求につき1個のLEDのGRB各8ビットを最上位から送る。外部デジタル基準350 MHz、Quantum 131クロック。1ビットは3刻み393クロック、0は1刻みHigh・2刻みLow、1は2刻みHigh・1刻みLow。High/Lowの長さは131または262クロック（374.286または748.571 ns）。転送前と転送後に808刻み以上Low（302.42 µs以上）を保つ。上記の論理幅と順序、24ビット全体が検証対象。電圧、負荷、TR-1um配線遅延および端子の立上り時間は未測定。[Worldsemi WS2812Bデータシート、Data transfer time](https://www.mouser.com/datasheet/2/813/WS2812B-3401633.pdf)・[公式bio-simの350 MHz設定例](https://github.com/baochip/bio-sim/tree/7e9c9615e1c900c7ddae1c4645a87078b217abc3)

GPIO0のREQを介し、GPIO31～8のGRBを受理、GPIO1に直列出力、GPIO2にDONEを公開する。ホストはDONEまでREQを維持し、次はREQとDONEの解除後に要求する。光源からの応答は不要。取込み後に変化した並列データは処理中の色に影響しない。リセットで転送を破棄、出力を解放する。次の要求では先行Lowから開始する。
