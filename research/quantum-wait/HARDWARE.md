# DabaoでFIFOを使って5本を比較する

実機判定は **NOT_TESTED**。今回の環境にはDabaoのシリアルポートが見つからなかった。試験はUSBシリアルで操作できる専用のDabao、FIFO0を使えるdabao-console、公式bio-loaderを使用する。外部ピンを設定する命令は5本とも含まない。ローダーは保存済みプログラムを置き換えるため、復元する元のコード・端子設定・Quantum設定を先に控える。[ローダー](https://github.com/baochip/bio-loader/tree/a827a3c944c44c1b507e4eab55c76fc67871a8ca)・[コンソールのコア・FIFO割当](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/apps-dabao/dabao-console/src/cmds/bio.rs#L290-L299)

1. WSL/Linuxでリポジトリのルートから5本を組み立てる。公式bio-simのソースとGNU RISC-V binutilsを使用する。この手順にはシミュレータのビルドは要らない。

   ```sh
   python3 research/quantum-wait/access_matrix.py build/bio-sim build/wait-board --prepare-only
   sha256sum build/wait-board/aligned/{A,B,C,D,E}/code.bin
   ```

2. 各試行の前にボードをリセットし、空のFIFO0と、他のプログラムがFIFO0を使っていないことを確認する。保存済みコードが自動起動する環境では新しいコードのロード完了までnonceを送らない。コンソールのアップロード完了処理が、前の割当コアを停止し、新しいイメージと整数分周を設定して再起動する。使用コアは割当ログで特定する。fclkは実機設定またはログで確認してHzで指定する。以下はQ=256、Aを選ぶ例。[再ロードと実周波数ログ](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/apps-dabao/dabao-console/src/cmds/bio.rs#L150-L246)・[HALの整数分周選択](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/libs/bao1x-hal/src/bio_hw.rs#L297-L365)

   ```sh
   PORT=/dev/ttyACM0
   CASE=A
   Q=256
   : "${FCLK:?set FCLK to the board BIO clock in Hz}"
   HZ=$(( (FCLK + Q / 2) / Q ))
   mkdir -p build/wait-board/hardware
   timeout 60s bio-loader --port "$PORT" --quantum "$HZ" --code "build/wait-board/aligned/$CASE/code.bin"
   script -q -c "bio-loader --port $PORT --console" "build/wait-board/hardware/$CASE-Q$Q-$(date +%s).log"
   ```

   `--quantum` は目標Hzを取る。基板の「Actual quantum frequency」とfclkから実際のQを照合する。読める環境ならSFR_QDIVの整数部と小数部0も記録する。分周値を確認できない試行はQ判定を保留する。

3. ターミナルで `bio tx 73` を1回実行し、1秒待って `bio rx 2 1` を実行する。第1引数は個数、第2は1語あたりの待ち秒数。先頭が16進 `4a`（74）ならBIOが要求を消費し、試験スロットまで到達した。続く `4b`（75）が後続処理の完了を示す。先頭が `49`（73）の場合は要求自体の残留を疑い、完了として数えない。コンソールはタイムアウト後にもデータを表示し得るため、その語は無効として扱う。[コンソールの送受信とタイムアウト](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/apps-dabao/dabao-console/src/cmds/bio.rs#L430-L487)

4. A/B/Cの判定はすべてのQで順に `4a 4b`。FIFOだけで確認できるのは到達と順序で、周期のサイクル精度はシミュレーションで評価する。D/Eは仕様外アクセスの観測欄に、両方の応答、先頭だけ、先頭にも未到達のいずれかを記録する。Aが失敗した場合はポート、コアの起動、Q、FIFOの所有と初期状態を先に確認する。
5. 各Q=254～258でA～Eをロードし直し、各試行を3回以上行う。ボード版、OS・コンソール・ローダー版、fclk、目標Hz・実Hz、Q、実行コア、コードのSHA-256、要求と2回の読取り、待ち時間・タイムアウトを保存する。ホストが応答しない場合は端末をCtrl-Cで終了し、USBを再接続してボードをリセットする。試行後は保存しておいた元のプログラム・設定を復元する。
