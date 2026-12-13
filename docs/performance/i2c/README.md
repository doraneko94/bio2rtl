# GPIOエキスパンダの通信速度とACK

同じC++マスターが、公式APBシミュレータと生成したULX3SボードラッパーのSCL・SDA・出力許可を観測した。機械語は1,312バイト、SHA-256 `f3fd2af98a72a9fe0a6e023d137071927e122db3f9a99fe921aaad1558162f37`。Dabao用セルフテストがロードするバイナリとも一致した。以下は固定した取引列のデジタルシミュレーションである。[全40条件の波形判定とPC列](results.json)・[共通マスター](../../../tests/timing/multiple_gpio/i2c_peer.hpp)

| モデル | 10 | 20 | 40 | 50 | 75 | 100 | 200 | 400 kHz |
|---|---|---|---|---|---|---|---|---|
| 公式BIO 25 MHz・Q=1 | PASS | PASS | ACK差 | ACK差 | ACK差 | ACK差 | ACK差 | ACK差 |
| 公式BIO 100 MHz・Q=1 | PASS | PASS | PASS | PASS | PASS | ACK差 | ACK差 | ACK差 |
| 公式BIO 700 MHz・Q=2、開始4,096 ACLK | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS |
| 同上、開始4,103 ACLK | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS |
| ULX3S生成RTL 25 MHz | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS |

## 判定と原因

マスターは宛先不一致のNACK、方向・出力設定、反復START、レジスタ読出し、GPIOの駆動・解放、最後のNACKとSTOPを実行する。SCLのHigh中にSDAの解決値とターゲットOEを確認する。SDAを解放したときはプルアップをモデル化し、能動Highも検出する。各1/4周期の剰余を次に繰り越す。公式側はスナップ無効、2段入力同期、コア0をロード・起動し、4,096または4,103基本クロック後に開始した。

100 MHz・100 kHzでは試験開始から39,500 ACLKで最初のDIR出力設定のACKが欠けた。SCLを上げた時刻にSDA=1、ターゲットOE=0。最後のPCは0xa6で、その直前に0x96のGPIO読取り、0x9cと0xa2のSDA・SCLマスク、0xa6の分岐を通っている。25 MHz・100 kHzでは最後のPCが0x22cで、0x94のポーリング先頭へ戻る条件分岐にいた。命令実行・ライブ入力ポーリングの位相に応じ、ACKスロットで必要な駆動をまだ観測できない。比較だけで一つの命令の異常や永久停止を確定することはできない。[BIO逆アセンブル](../../../examples/i2c_gpio_2bit/i2c-gpio-hw.dis)

成功した400 kHzの最後の測定ACKでは、第8クロック立下りからSDA駆動まで公式700 MHzで288または291 ACLK（0.411または0.416 µs）、生成FPGAモデルは25 MHzで3クロック（0.120 µs）。これは最後に測定したACKで、取引全体の最悪値ではない。25 MHz同士では専用回路がより短いSCL周期で取引を完了した。元BIOの全端子クロック時刻との等価性、規格全域、ボードでの最大周波数は未認定。

## Dabaoとの対応

Dabao実機用のXousセルフテストは主バスを400 kHzとして扱い、 `CoreConfig::TargetFreqInt(350_000_000)` を指定する。PC0/PC1はSCL/SDA、PC2/PC3はP0/P1。HALはクロックマネージャからFCLKを取得して整数分周を設定する。ボード設定の既定FCLK 700 MHzならQ=2になる。350 MHzは要求したQuantum周波数。実機でのFCLK計測値、クロック設定の起動ログ、実バスの立上り時間、ホストHALの開始位相・デューティ比は今回取得できていない。公式モデルの700 MHzはこの条件を置いたシナリオ。実機試験は **NOT_TESTED**。基板比較時はFCLKと `init_core` の戻り値、SCL/SDAを同じ取引で記録する。

調査したXous checkoutは `3fb952f0f81d83ed8dd44f57a6a68ec42f298578`。ローカルセルフテストの `src/bio_program.rs` のSHA-256は `a69b7e870df2ef8217e3abc307489ec42ff12e6e06de81bca662a8ced85fed9a`、`src/main.rs` は `57902a7757e4b24019a4a1805a69290aae904b1e5b5de6edb034a9ae4e0034ad`。[ボード既定値](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/libs/bao1x-api/src/offsets/dabao.rs)・[BIOサービス](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/services/bao1x-hal-service/src/servers/bio.rs)

```sh
bash tools/reproduce_fpga.sh build/i2c-platform
bash examples/performance/i2c/run.sh "$OBJ" build/i2c-platform/i2c build/i2c-peer
```

CPU・RAM・周辺回路は公式ソースからビルドしたまま使用する。マスターの刺激と判定は共通で、APBのホスト手順とFPGAのリセット手順だけを別々に実行する。
