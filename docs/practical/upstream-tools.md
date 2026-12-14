# BIO転送ツールの互換性試験

[公式Xous PR #1038](https://github.com/betrusted-io/xous-core/pull/1038)と[公式bio-loader PR #1](https://github.com/baochip/bio-loader/pull/1)のheadを検証した。[ビルド記録](../../examples/dabao-console/README.md)と日英の利用手順に同じコミットを固定した。

## 再現方法

Linux/WSLのbio2rtlチェックアウトで、Git、Cargo、Python 3.10以降とpyserialを使用する。作業先は新規ディレクトリを指定する。スクリプトは公式版2件と修正版2件を固定SHAで取得し、Gitと両READMEのSHAを照合する。上流の回帰試験と実CLIでの疑似端末試験を行い、全ケースの結果を[保存済みの記録](upstream-matrix.json)と照合する。

```bash
python3 -m venv /tmp/bio-serial-env
source /tmp/bio-serial-env/bin/activate
python -m pip install pyserial==3.5
bash tests/practical/check_upstream.sh /tmp/bio-upload-check
```

Xousについては、実際の `bio.rs` をコンパイルし、キーストア・コア・GPIOサービスだけを試験実装に置き換えた。クライアントは各コミットの実際のPythonスクリプトを使用した。照合対象はホスト終了コード、送ったコマンド、保存領域全体、起動コアに渡した機械語、保存したキーだけを引き継いだ再起動後の機械語である。物理USB、RRAMへの電源遮断、実際のGPIO配線は **NOT_TESTED**。ターゲットでの実行結果や物理波形の一致はこの試験の判定対象に含まれない。

## 4通りの結果

公式Xousは `19bdc46729c7c8ebe8842d3573f9146632ad0a5a`、公式bio-loaderは `a827a3c944c44c1b507e4eab55c76fc67871a8ca`。各組み合わせ11ケース。一般的な8バイトの加算ループ、3,840バイトの全領域、カウンタ、PDMの通常転送・起動に加え、CRC異常、データ途中の応答消失、短い画像のpadと最大画像の最終応答消失、端子設定の保存失敗、エコーと応答の分割・一括受信を試した。

| Xous | bio-loader | pad完了応答を消失 | 最終チャンクの完了応答を消失 | 一括受信時の応答表示 | 端子設定保存失敗時の送信回数 |
|---|---|---|---|---:|---:|
| 公式 | 公式 | 再送後にゼロを保存、CLIは正常終了 | 保存済みだがreloadせず正常終了 | 0 | 4 |
| PR | 公式 | 再送で完了、reload後も一致 | 再送で完了、reload後も一致 | 0 | 4 |
| 公式 | PR | 再送せず異常終了、保存済み画像は一致 | 同左 | 1 | 4（旧形式の応答） |
| PR | PR | 再送せず異常終了、保存済み画像は一致 | 同左 | 1 | 1（理由を表示） |

旧ホストの再送でゼロになった短い画像では、実行コアにも再起動後にも元の機械語を確認できなかった。修正ホストは単独のERR・データ途中のタイムアウトを再試行する。端末の版を照会できないため、完了応答を失った場合は安全側で停止して全転送のやり直しを案内する。修正ターゲットは明示的にpadや最終チャンクを再送した場合も内容を保持する。4組とも、分割受信時は対話応答を1回表示した。

## 単体試験と適用条件

- Xousの18試験を公式版で個別に実行したところ、17件でアサーションが失敗し、1件で解放中の二重panicが発生した。修正版は18/18。対象は空・欠番、最終チャンクの再送、中断後に新しい転送を開始したときの古いチャンク、画像・有効フラグ・端子・周波数の書込み失敗、部分的なGPIO予約・解除と再試行である。[対象試験](https://github.com/doraneko94/xous-core/tree/13140b2150d0ebbfe246316aa3c80c115b2e9425/apps-dabao/dabao-console/tests/bio-loader)
- Xousはコード保存前に書込み中を記録し、全キーの保存が終わってから有効化する。単一スロットのため中断時に旧版へ戻す保証はない。転送開始は既存の `bio ready`、短い転送の終端は `bio pad` で識別する。総バイト数を通知しないプロトコルのため、送信側が連続した先頭部分だけでpadを送ると、その長さの正常な画像と区別できない。個々のキーストア書込みが電源遮断時にどう振る舞うかは実機未確認。
- bio-loader公式版はクリーンなpipx導入後、リポジトリ外で `ModuleNotFoundError`。修正SHAをGitHubからpipxで導入し、作業ツリー外でCLIヘルプとモジュール読込みを確認した。送受信試験11/11。Windowsのreadline未導入、分割・一括受信、再接続、無応答、理由付きERR、裸のERRの再送を含む。[対象試験](https://github.com/doraneko94/bio-loader/tree/65b53254c126c10c66263656139eb51b200167ed/tests)
- Xousの本体差分は汎用BIO転送コマンド1ファイル。ホストの本体差分はPythonモジュールとパッケージ設定。両PRともデモ専用のシェルコマンド、機械語の識別、専用端子割り当てや50 kHz制限を追加していない。bio2rtl側に配布する3ファイルで、メインCPUから試験信号を供給する。[デモ用コンソール](../../examples/dabao-console/README.md)
