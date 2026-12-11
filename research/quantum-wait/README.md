# 正規Quantum読取りの再試験

公式 bio-sim のコミット 7e9c9615e1c900c7ddae1c4645a87078b217abc3、GNU RV32I binutils、Python 3 を使う。公式のビルド手順で作成したシミュレータを渡す。出力先にはローカルのELF、コード、公式ツールによる検査後の逆アセンブル、JSON設定、ログが生成される。

```sh
python3 research/quantum-wait/replay.py "$BIO_SIM" "$BIO_SIM/build/bio_sim" build/quantum-wait
diff research/quantum-wait/observations.json build/quantum-wait/observations.json
```

## Dabaoでの観測

専用の試験用Dabao、USBシリアル、bio-loader、FIFO0の利用権を持つdabao-consoleを使用する。外部端子の配線は不要。アップロードはDabaoに保存されたBIOプログラムを置き換えるため、元のコードと設定を保存しておく。ホストが73を送り、BIOが74を返したときだけ進行を確認したと記録する。各試行はロード後の空のFIFOから開始する。

1. コンソール起動ログでBIOのfclkを確認する。下例の `FCLK` に実測またはシステムが報告したHzを設定する。指定したQuantum周波数から整数分周を選ぶため、起動時の実周波数とHALの分周式の両方でQを照合する。
2. シリアルターミナルを閉じ、まず対照プログラムをロードする。次に同じQで `fifo_wait` をロードする。Q=255、256、257ごとに繰り返す。

```sh
PORT=/dev/ttyACM0
Q=256
KIND=fifo_control
bio-loader --port "$PORT" --code "build/quantum-wait/$KIND/code.bin" --quantum "$(( (FCLK + Q / 2) / Q ))"
```

3. ターミナルで同じポートを開く。アップロード完了と実周波数を記録する。コンソールで `bio tx 73` を実行し、1秒後に `bio rx 1 1` を実行する。16進出力 `4a` が成功、タイムアウトは観測時間内に応答なし、`49` は元の要求が残っており未処理。タイムアウト後に表示されるデータは無効。対照で成功しない試行は判定保留。
4. 各Q・各プログラムを新規ロードして3回以上実行する。ボード版、コンソール版、fclk、実分周値、コードSHA-256、送受信、経過時間、タイムアウトを記録し、ターミナルのログをローカルの `build/quantum-wait/hardware/` に保存する。最後に元のコードと設定を復旧する。

この作業環境でのDabaoはNOT_TESTED。実行済みの公式シミュレーションと英語の投稿原稿は同じディレクトリにある。[コンソールのtx/rx実装](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/apps-dabao/dabao-console/src/cmds/bio.rs) · [bio-loader](https://github.com/baochip/bio-loader/tree/a827a3c944c44c1b507e4eab55c76fc67871a8ca) · [Issue原稿](ISSUE.md)
