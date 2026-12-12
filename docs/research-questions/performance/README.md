# 低速比較の境界と追試

* **非同期短パルス**。25 MHz、Q=512で両算術BIOの32立上りを再生し、各状態の保持を512から320 ACLKに短縮すると、公式同期器から見た立上りは31回になる。192 ACLKでは16回。最初に対応が崩れる段階は物理端子の直接エッジと入力スナップの関係である。入力条件を強制して短パルスを同じイベントに数えることはできない。使用した5保持時間、刺激生成、反例を保存した。[試験](../../../examples/performance/sweep.py)・[入力列と結果](../../performance/speed-sweep.json)
* **I²Cの欠落ACK**。100 MHz/Q=1、100 kHzのDIR書込みでOEがLow駆動になる前にSCLが上がる。連続した直近48 PC遷移、GPIO、OE、マスターのバイトとビット位置を保存した。取引途中に止まった条件は最初の観測差まで、成功した条件は固定取引列の末尾まで実行した。未解決の問いは、実機HALの非対称なSCL区間、実FCLK、バスRCによる追加余裕がこの判定をどこまで変えるか。[実行手順と結果](../../performance/i2c/README.md)・[公式CPU観測器](../../../tests/timing/multiple_gpio/i2c_peer.cpp)
* **3.3 Vのブレッドボード速度**。帰還加算器のカウンタ出力から最終キャリー、MUX、FFまでの最大・最小遅延に、パッケージ間配線、負荷、クロックのスキューが加わる。資料の別電圧での代表値を足して保証値にすることはできない。メールボックスも595の確定から165ロード解除までのsetup/holdが必要。次の追試は負荷、電源、温度、入力位相を記録した実機測定である。[数字付き配線とデータシート](../../performance/README.md)
* **認識の初回失敗**。基準版では加算と保存／独立シフトの個々の状態を全出力へ結び付けられず、条件付き全体構成は0/6だった。分岐による飽和では旧状態の上限を使えず、BDDの演算範囲も広がった。今回、上限制約を条件分岐で精密化してから状態更新を照合し、全出力を既存端子モデルへ結線する。初回結果と両実装を保存した。入力幅や複合接続が製品と一致しない場合は照合を打ち切る。[初回の診断](../../performance/baseline.json)・[状態照合](../../../src/spec/connected.rs)・[配線](../../../src/spec/connected_ports.rs)

## 旧Python中間ファイルの追加比較

正式な実行可能入力のTR-1um 5回路・10比較と、歴史的なテキスト入力を使う `make compare-python-outputs` は別の検査であり、どちらも通った。さらに中間段のファイルまで旧Python版とバイト比較すると、I²Cの00_frontend/semantic.svの524・525行で、Rust版は可変シフト量に `& 32'd31` を適用する。RV32のシフト量を下位5ビットに限定する処理は今回の基準コミット以前から存在する。Python版との中間バイト一致はFAILとして残した。[元の処理](https://github.com/doraneko94/bio2rtl/blob/d4bef8d3/src/semantic_ssa/systemverilog/values.rs#L135)

```sh
make compare-python-outputs
cargo run --locked --example compare-mapped -- build/historical-regression --python-all --signal-traces build/historical-traces
```
