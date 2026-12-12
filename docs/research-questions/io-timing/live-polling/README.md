# ライブ端子を読む命令ループの時間付き抽象化

## どこまで再現するか

I²C GPIO Expanderの機械語では、端子を読むPCは0x5a、0x96、0x444。現在の命令CFG解析で、次の読取りまでの距離はそれぞれ3～29命令、21命令以上で上限未確定、15命令。これは退役命令の距離で、入力がいつ変わるか、命令RAMの応答に何ACLKかかるかを表さない。既存のイベントFSMDは初期化後の条件付きデータ転送を検証し、公開をG_DATA.QとG_DIR.Qに結び付ける。新しいスナップ用の厳密経路をこの実行形式に適用すると、最初に `word_updates::successors` がPC 0x3f4の圧縮 `jal 0x490` を拒否する。サブルーチンには0x508と0x51eの戻り命令もある。

Clock Dividerでは0x18でGPIOを読む。次回まで3～11退役命令で、実行可能な明示的Quantum待機を経由しない。スナップ用変換は `sampled::transfer_at_reads` で停止する。既存の分周器専用サイクル契約、I²Cイベント回路、ULX3S回路の通信試験をそれぞれ別の評価として保存した。

[実行可能なI²C機械語](../../../../examples/i2c_gpio_2bit/i2c-gpio-hw.dis) · [分周器機械語](../../../../examples/clock_divider_by4/clock_divider_by4.dis) · [実装時点のCFG](https://github.com/doraneko94/bio2rtl/blob/0e99f34317713c7816fdad9d51f9f66f690cfec4/src/word_updates/mod.rs) · [スナップ転送](https://github.com/doraneko94/bio2rtl/blob/0e99f34317713c7816fdad9d51f9f66f690cfec4/src/word_updates/gpio/sampled.rs)

## 公式APBモデルでの通信

[外部ピア](../../../../tests/timing/multiple_gpio/i2c_peer.cpp) は元の機械語を公式シミュレータのIMEM0へロードし、二段同期、入出力スナップ無効、Q=1、コア0起動で試験する。アイドル4,096 ACLKの後、アドレス不一致のNACK、DIR/OUTへの書込み、反復STARTによるOUT・INPUT・IDの読取り、STOP後の解放を検査する。SDAは外部のLow駆動または解放と、BIOのDATA/OEで解決する。ホストはBIOの内部状態を見てバスを遅らせない。端子がHighの間にターゲットが能動的にHighを駆動することも検出する。

| ACLK | SCL | 結果 | 最初の不一致・観測量 |
|---:|---:|---|---|
| 25 MHz | 10 kHz | 全取引完了 | 554,375 ACLK |
| 25 MHz | 100 kHz | MISMATCH | 5,375 ACLK、書込みアドレス0x84のACKスロットでターゲットが解放 |
| 25 MHz | 400 kHz | MISMATCH | 1,343 ACLK、同じアドレスのACKスロットで解放 |
| 100 MHz | 10 kHz | 全取引完了 | 2,217,500 ACLK |
| 100 MHz | 100 kHz | MISMATCH | 39,500 ACLK、DIRレジスタ番号0x00のACKスロットで解放 |
| 100 MHz | 400 kHz | MISMATCH | 5,375 ACLK、書込みアドレス0x84のACKスロットで解放 |

生成したイベント駆動のULX3Sラッパーは、既存試験の100/400 kHz各40開始位相を通過する。公式BIOの上表は指定の起動・入力波形での有限観測であり、全周波数での保証やハードウェアエラッタの根拠にはできない。生のDATA・OEと期待SDAは[観測記録](i2c.json)に保存した。実機はNOT_TESTED。

```sh
bash tools/bio_reference/composition/build_observer.sh "$BIO_SIM" "$OBJ" tests/timing/multiple_gpio/i2c_peer.cpp "$D/i2c-peer"
"$BIO2RTL" deploy examples/i2c_gpio_2bit/i2c-gpio-hw.dis -o "$D/i2c-event"
for mhz in 25 100; do
  for scl in 10000 100000 400000; do
    "$D/i2c-peer/observe" "$D/i2c-event/program.bin" "$mhz" "$scl" "$D/i2c-peer/$mhz-$scl.json"
  done
done
```

## 残る証明義務

必要なのは、呼出し・戻り、ローカル記憶、ポーリング中に進む入力同期、自己駆動を含む読返しを保った、端子アクセスから次の端子アクセスまでの経路要約である。期待する結果は、受付、ACKのLow駆動、解放の条件とACLKの範囲、および入力が変化しない間の端子保持。二つのスナップを一つにまとめる近似は、[最小の二時点比較](../../../../tests/timing/multiple_gpio/two_epochs.S)で反例を持つ。第1入力のbit 0が1、第2入力が0のとき、期待値1が0になる。[SAT・端子反例](../../../io-timing/multiple-gpio/negatives.json)

今回の探索は、各明示的な待機後のCFGを次の待機までトポロジカル順に一度処理し、分岐をワードDAGで結合する範囲で行った。ライブI²Cの呼出しで停止した時点でスナップ領域の探索数は0。有限ピア試験は6設定、各1取引系列で、最初の不一致で打ち切る。コントローラのための空きワードがない入力と、区間内ループを持つ入力も未対応。次の調査対象は、戻り先を伴う退役境界の要約、解決済みピン値と内部フェッチ位相を同時に関係付ける帰納不変条件、進行を要求できないポーリングの条件付き時間上界である。
