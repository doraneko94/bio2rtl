# Quantumとフェッチの波形の読み方

## 試験環境と信号

bio-sim 7e9c9615e1c900c7ddae1c4645a87078b217abc3 の標準APBハーネス、`SIM`・`USE_OSS_BRIDGE`・`REGISTER_RAM` 経路、Verilator 5.020のFSTを使用した。ソースを固定してビルドし直した実行ファイルでも100条件を再生した。fclk設定350 MHz、pclk=fclk/8、コア0のみ、GPIO設定0、内部整数分周、小数部0。ハーネスは16 pclk立上りだけリセットし、解放後さらに16立上りを待つ。波形の絶対psはハーネスが整数psに丸めた半周期による。通常はコアと分周器を同時に再起動する。位相試験は分周器だけを再起動し43 fclkとAPB設定時間を経てコアを開始する。[APBと時間刻み](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sim/sim_main.cpp#L217-L243)・[分周設定と開始操作](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sim/sim_main.cpp#L730-L784)

観測原点はコア0の `en_sync` が初めて有効になった後のfclk立上り。各試行で4,096立上りを観測した。CSVの1行は立上り**直前**の値で、`core_rise` はその立上りで実際にゲート済みコアクロックも上がったことを示す。VCDは元のFSTの絶対時刻と両側の変化を保持する。`mem_addr` はバイト番地、`ram_a` はマクロのワード番地。シミュレーションRAMは入力番地で読み出したデータを登録する。独立した登録済みアドレス線はないため、`last_ram_a` は、直前までにチップイネーブルが有効なRAMクロックでサンプリングされた最後の番地として導出した。`ram_q` は実際の登録済みデータ。[信号の実名](results/signals.json)・[RAM読み出しモデル](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/lib/bioram1kx32.v#L38-L49)

| 測定列 | 定義 |
|---|---|
| `quantum_pulses`、`pulse_spacings`、`steady_from_pulse` | パルス回数、観測した全種類の間隔、その後の全間隔がQになる列の開始。コアが既に実行中でも分周器は進む |
| `write_windows` | 書込み待機を初めて観測した辺と、同じ書込みを進めたコア立上り。差が待ち時間。各ペアが最初の利用可能なパルスを使用することを検査 |
| `read_windows` | 読取り要求の開始、最初に通ったコア立上り、要求の解消。未解消はnull。コア立上り1回で命令が退役するとは限らない |
| `grant_edges` | `quanta_halt` が有効なまま通ったコア立上りの番号。隣接差が実際の解除の間隔 |
| `retired` | 公式RVFIの退役条件 `resetn && (launch_next_insn || trap) && dbg_valid_insn` を実際のコア立上りで計数。通常ビルドは性能カウンタ無効。末尾の自発的なループも含む。全試行でtrapは0 |
| `first_read_fetch_miss` | 読取り要求中に通ったコア立上りで、最初に命令フェッチ要求が有効かつreadyが0だった時点。仕様外の読取りの診断用 |
| `repeated_projection` | 同位相の3時点。隣り合う2周期の全fclk辺で、時刻を除く記録済み信号を比較 |
| `fifo_writes`、`fifo` | コア側の書込み時刻・値とAPB側から回収した語。2系統を照合。GPIO変化数は全行0 |

[退役条件の出典](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/picorv32.v#L2065-L2073)・[全条件の最終PC、退役数、イベント時刻](results/measurements.csv)

## 同じ命令列で分かれた箇所

Eの第1スロットの書込みはQ=255では辺279、Q=256では280で進む。続く読取りでは、レジスタファイルのいずれかの読出し番地が20になると `quanta_rd` が立つ。このケース分岐は `ren1/ren2` で修飾されていない。書込み側は `wen && waddr==20` で `quanta_wr` が立つ。両者のORが `quanta_halt`。内部モードでは分周器 `penable` の登録値が `quantum` になり、Quantum原因のstallは `quanta_halt && !quantum`。ゲートはstallが解けたときコアにクロックを通す。[レジスタファイル](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/bio_bdma.sv#L2106-L2244)・[stallとQuantum](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/bio_bdma.sv#L689-L711)・[クロックゲート](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/bio_bdma.sv#L1857-L1868)

| Eのコア立上り | PC | フェッチ番地 | valid | ready | dead_cycle | 次の観測 |
|---|---:|---:|---:|---:|---:|---|
| Q=255、1044 | 0x10 | 0x14 | 1 | 1 | 0 | 1045で読取り要求が解消、1048で75を公開 |
| Q=256、1048 | 0x10 | 0x14 | 1 | 0 | 1 | 命令RAM応答を取り込めず |
| Q=256、1304 | 0x10 | 0x14 | 1 | 0 | 1 | 再び同じready位相 |
| Q=256、1560・1816・2072 | 0x14 | 0x14 | 1 | 0 | 1 | 記録した信号が2周期連続で全辺一致 |

RAMの登録とハンドシェイクはゲートの外のaclkで進む。ローカル読取り中は `ready = valid_d && !dead_cycle && valid`、次の `dead_cycle = valid_d && ready`。validとvalid_dを保持する間はreadyが1クロックごとに反転する。偶数間隔の許可では同じ位相に戻り、この例では毎回ready=0。奇数間隔では位相が入れ替わり、応答を取り込めた。B/Cの書込みリタイア後は読取り要求が残らず、同じ分周設定でも後続処理を実行できた。公開チップRTLの該当モジュールと分周器はシミュレータ版とバイト単位で一致した。2周期の一致は観測した射影に限る。実チップのRAMマクロ、ゲート、初期状態を含む形式的な閉路は未証明。[Q=255波形](results/waveforms/E-255.vcd)・[Q=256波形](results/waveforms/E-256.vcd)・[公開チップRTL](https://github.com/baochip/baochip-1x/blob/750f0e844bfd0a1bb238aa40c99ee1949e3f7ed5/rtl/modules/bio_bdma/rtl/bio_bdma.sv#L1811-L1840)
