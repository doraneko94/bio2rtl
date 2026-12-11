# BIOのQuantum待機とx20のアクセス方向

公式の待機命令は `mv x20,x0`。書込み1回と連続2回は、試験した全設定で要求後の最初のQuantumパルスに同期して再開した。偶数設定で観測期限まで後続のFIFO出力に届かなかったのは、x20を**読んだ**プログラムだった。前回の「正規Quantum読取り」という説明を訂正する。以前の対照にもx20への書込みが1回ある。[公式のレジスタ表](https://github.com/baochip/baochip-1x/blob/750f0e844bfd0a1bb238aa40c99ee1949e3f7ed5/docs/src/ch02-00-bio-overview.md#L29-L32)・[公式SPI例](https://github.com/baochip/baochip-1x/blob/750f0e844bfd0a1bb238aa40c99ee1949e3f7ed5/docs/src/ch02-00-bio-overview.md#L150-L185)・[公式Cヘルパー](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sw/include/bio.h#L100-L102)

## 比較結果

5本はFIFO0でホストの73を読み、アクセス前に74、通過後に75を書き、所定回数が終わるとローカルループに入る。同じ命令数・アドレスに揃えるために空きスロットにはNOPを置いた。通常配置では第1スロットはPC 0x0c、第2は0x10、終了ループは0x20。GPIOは設定も駆動もしない。表はホストが実際に回収した10進の値。[各プログラムと共通部](programs)・[全100条件の測定値](results/measurements.csv)

| 試験 | 第1・第2スロット | Q=254 | Q=255 | Q=256 | Q=257 | Q=258 |
|---|---|---|---|---|---|---|
| A | NOP、NOP | 74,75 | 74,75 | 74,75 | 74,75 | 74,75 |
| B | 書込み、NOP | 74,75 | 74,75 | 74,75 | 74,75 | 74,75 |
| C | 書込み、書込み | 74,75 | 74,75 | 74,75 | 74,75 | 74,75 |
| D | 読取り、NOP | 74 | 74,75 | 74 | 74,75 | 74 |
| E | 書込み、読取り | 74 | 74,75 | 74 | 74,75 | 74 |

整数分周をQ、小数部を0とする。定常時の解除機会はQ fclkごとにあり、書込みからの待ち時間は要求位相で決まる。Cの2回の解除間隔は、表の順に254、255、256、257、258クロック。Q=256で要求開始・再開は47→280と285→536、待ち時間は233と251、後続のFIFO公開は541。初回パルスを含むすべての間隔と定常列の起点も記録した。分周器の再起動直後には過渡的な間隔がある。[公式のQDIV設定・周期式](https://github.com/baochip/baochip-1x/blob/750f0e844bfd0a1bb238aa40c99ee1949e3f7ed5/docs/src/ch02-00-bio-overview.md#L1027-L1055)・[分周器の24ビット計数](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/pio_divider.v#L31-L70)・[書込み2回の波形](results/waveforms/C-256.vcd)

通常配置9設定（上表とQ=7,8,31,32）、1命令移動3設定、分周器を先に起動した位相変更3設定、3周ループ5設定を各プログラムに適用した。Q=256では位相変更によりCの最初の解除が280から208に移った。BとCの計40試行で90回の書込みを照合した。D/Eも今回の全配置で偶数・奇数の差を示した。到達性・永久停止の形式証明、外部ピンクロック、分数分周、シリコンはこの試験の範囲外。[測定項目と信号](TRACE.md)・[Dabaoの手順](HARDWARE.md)

## 再現

公式bio-simを下記の版で取得して通常の手順でビルドする。VerilatorのFSTトレース、Python 3、GNU RISC-V binutils、GTKWaveの `fst2vcd` を使用する。標準ハーネス、CPU、RAM、クロックゲートへの変更は要らない。通常のbio2rtl CLIはこれらの研究用ツールを必要としない。

```sh
git clone https://github.com/baochip/bio-sim.git build/bio-sim
git -C build/bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
make -C build/bio-sim build
git -C build/bio-sim fetch origin refs/pull/9/head
git -C build/bio-sim show f3ae9ad4e0ea464bc49dd27d9d85ff88b65bc832:sw/bio_errata_check.py > build/pr9_checker.py
python3 research/quantum-wait/access_matrix.py build/bio-sim build/wait-access --comparison-checker build/pr9_checker.py
diff research/quantum-wait/results/measurements.csv build/wait-access/measurements.csv
diff -r research/quantum-wait/results/waveforms build/wait-access/waveforms
```

`--comparison-checker` は任意。公式mainと未マージPRの検査器を独立に実行した。各試行のFST、APB設定、機械語、逆アセンブルは指定したローカル出力先に残る。公開した波形はFSTから抽出した連続区間で、時刻の単位はps。[検査結果と機械語のSHA-256](results/images.json)・[測定スクリプト](access_matrix.py)

旧調査の[観測値](observations.json)、[試験プログラム](../../tests/spec/selection/explicit_wait.S)、[再生スクリプト](replay.py)は元の結果を再生するために保存した。旧観測器のGPIO読取り回数、旧APB試験のGPIO出力変化数、今回のFIFO応答はそれぞれ別の指標である。

## 上流への報告判断

2026年12月11日時点で、リンク後検査のPR #6とシンボル付きJALの修正PR #7はマージ済み。LUI/AUIPCの即値中のフィールドや圧縮命令を扱うPR #9と、関連するIssue #28はopen。DとEでは命令のソースオペランドとして明示的にx20を使っている。公式検査器の守備範囲は既知エラッタの検出で、書込み専用レジスタのアクセス権検査は別の機能になる。新規ハードウェアエラッタを報告する根拠は得られなかった。文書の補足や任意の警告を相談する場合の英語原稿を用意した。[PR #6](https://github.com/baochip/bio-sim/pull/6)・[PR #7](https://github.com/baochip/bio-sim/pull/7)・[PR #9](https://github.com/baochip/bio-sim/pull/9)・[Issue #28](https://github.com/baochip/baochip-1x/issues/28)・[未投稿の英語原稿](ISSUE.md)
