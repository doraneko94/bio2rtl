# Dabao実機試験前の修正と再現結果

比較元はbio2rtl `1af191ceb1ba5b86c3c860f7343980f22ae583bc`。両デモの実機判定は **NOT_TESTED**。

実機デモは**WindowsのPowerShell**で[修正版bio-loader](../../README_ja.md#bio-loader)を使う。以下のシミュレーションとホスト試験は**WSLのBash**で再現できる。[通常のUbuntu WSLとRustの準備](../SETUP.md#ubuntu) · [追加ツール](../SETUP.md#tools)

## シミュレータへ渡す試験列

| 試験列 | 入力数／期待値数 | 修正前 | 修正後 |
|---|---:|---|---|
| PDMの期待値末尾を削除 | 286／285 | 公式APBが285件一致で終了 | 起動前に終了コード2 |
| PDMの期待値末尾を追加 | 286／287 | シミュレータを起動 | 起動前に終了コード2 |
| PDMの期待値を空にする | 286／0 | シミュレータを起動 | 起動前に終了コード2 |
| PDMの両配列を空にする | 0／0 | シミュレータを起動 | 起動前に終了コード2 |
| カウンタのCSVヘッダーのみ | 0／0 | シミュレータを起動 | 起動前に終了コード2 |
| PDMの最後の期待ビットだけ反転 | 286／286 | 286件目で例外終了 | 公式APBで286件目に不一致、終了コード1 |
| 公開中のカウンタ、PDM | 574／574、286／286 | 574件、286件一致 | 公式APBで同数のDATA・OE一致 |

異常入力は公開データの一時コピーから作った。5件すべてで起動を監視し、修正後のエラーにファイル名と両方の件数が含まれること、成功表示がないことを確認した。末尾反転時の実測DATA/OEは `0x00000000/0x00010000`、期待は `0x00010000/0x00010000`。短い正常な2件の列も受理された。

**WSLのBash** で[READMEの再現手順1](../../README_ja.md#rebuild)に従って公式bio-sim（`7e9c9615e1c900c7ddae1c4645a87078b217abc3`）をビルドし、`BIO_SIM` を設定する。同じ端末でbio2rtlのリポジトリ直下から実行する。

```sh
python3 -m unittest discover -s tests/practical -p test_simulate_demo.py
D=examples/counter_capture_8bit
python3 examples/simulate_demo.py "$D/program.bin" "$D/sequence.csv" "$BIO_SIM/build/bio_sim" build/preflight/counter --divider 500 --quantum-hz 50000
D=examples/serial_pdm_8bit
python3 examples/simulate_demo.py "$D/program.bin" "$D/vectors.json" "$BIO_SIM/build/bio_sim" build/preflight/pdm --divider 500 --quantum-hz 50000
```

## 配布用dabao-console

修正前の両版は `test` と `test unknown` で従来コマンドの一覧だけを返し、初期化前の `test counter` はinitを求めた。修正後は両版でトップのヘルプに当該デモの構文が載り、デモ名だけでも同じ構文を表示する。

```text
test counter init | count <N> | capture | reset | close
test serialpdm init | level <0..255> | reset | start | stop | close
```

固定Xousのコマンド切出しと配布用Rustコードをホスト側で実行した。前後・連続空白付きの `test counter count 1` と `test serialpdm level 42` は、修正前にどちらも書込み0回、修正後はそれぞれGPIO書込み2回と26回。初期化してTICKを止めた状態で、引数不足、数値形式エラー、負数、LEVEL=256、余分な引数による書込みは0回だった。従来のechoも確認した。試験用HALの書込み記録を使用した。

**WSLのBash** で実行する。Dabaoへの接続は不要。

```sh
mkdir -p build/preflight
rustc --edition=2021 --test tests/practical/console_dispatch.rs -o build/preflight/console-test
build/preflight/console-test
```

### クリーンビルドしたUF2

デモ用UF2の作成・書き込みは**WindowsのPowerShell**で行う。[カウンタ用](../../examples/counter_capture_8bit/dabao-console/README.md) · [PDM用](../../examples/serial_pdm_8bit/dabao-console/README.md)

Xous `3fb952f0f81d83ed8dd44f57a6a68ec42f298578` の独立した2コピーへ、それぞれの `replacement/` だけを導入し、`cargo xtask dabao dabao-console` でビルドした。配布ソースとのバイト一致、UF2の全ブロック番号・サイズ・マジック、ペイロード内の各デモ固有のヘルプを確認した。

| デモ | apps.uf2 のバイト数 | 今回のビルドのSHA-256 |
|---|---:|---|
| counter_capture_8bit | 599,552 | `adcfb92c1b5d1758b8d251a772082db5e7d6d8a38de2991268a6017eff35e749` |
| serial_pdm_8bit | 706,048 | `73496a237c2b26f29c852accaf5a42442108f0a76d01c3140f81b0aa63e50954` |

各デモの `dabao-console/apps.uf2.sha256` に今回の値を保存した。Dabaoへの書込みと実機でのヘルプ表示は **NOT_TESTED**。

## 外部bio-loaderの対話受信

baochip/bio-loader 0.1.0（`a827a3c944c44c1b507e4eab55c76fc67871a8ca`）の別コピーで検証した。同じ受信塊に含まれるエコーと応答を与えると、修正前の `Counter signal sequence complete` の表示は0回、接続単位の受信バッファを導入した後は1回だった。送信はどちらも1回。複数行と分割CRLFを含む試験も修正前に失敗した。

ローカルパッチの変更対象は外部リポジトリの `bio-loader/bio_loader.py` と `tests/test_console_lines.py`。修正版 `029ebe1e05c42723148667140d55e8a89aa03dfa` で、複数行、分割受信、無応答・途中行のタイムアウト、中断後に同一ポート名へ再接続したときの残留データを含む4試験が合格した。別のクリーンコピーにパッチを適用して再現した。疑似端末で両BIOを転送し、50 kHzで対話モードへの移行も確認した。

**未修正の固定版を使う場合、応答表示が消えてもコマンドが実行済みの可能性がある。`count` を再送すると二重計数になり得る。** 実機で応答がまとまって届く頻度は未測定。この試験時点ではパッチを上流へ投稿していない。

以下は当時のローカルパッチを使った再現手順。**WSLのBash** で外部のbio-loaderの未修正コピーに移動し、パッチのパスを実際の保存先に置き換える。現在の[実機用の修正版](../../README_ja.md#bio-loader)には受信修正が含まれるため、パッチの適用は不要。

```sh
git apply --check /path/to/bio-loader-console-lines.patch
git apply /path/to/bio-loader-console-lines.patch
python3 -m unittest discover -s tests -p test_console_lines.py
```

## 回帰試験

`cargo test --all-targets --all-features --locked` は169件合格。実行可能な逆アセンブルを用いたrelease-regressionが合格し、TR-1umの既存5回路・10比較でセル数・総面積の差はすべてゼロだった。配布BIO、専門IC配線、生成RTL、ビットストリーム、既存の刺激・期待値は基準コミットと同じ。
