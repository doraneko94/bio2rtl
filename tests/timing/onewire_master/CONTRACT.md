# 1-Wire標準速度マスタ

単線オープンドレインDQ（GPIO3）をLow駆動または解放する。GPIO0が要求、GPIO1～2のコマンドは0＝リセット＋プレゼンス検出、1＝write-zero、2＝write-one、3＝read-bit。ホストは要求とコマンドをDONE（GPIO16）まで保持し、要求を下げてDONEの解除を待つ。RESULT（GPIO17）は最後の読取りビットまたはプレゼンス有無を保持する。リセット時は処理を中断し端子を解放する。リセット・任意個のビット操作を繰り返し、ホストがLSB先頭のバイト列を構成する。単一マスタ、外部プルアップ付きで、リセット中にスレーブからの応答が無い場合もDONEとRESULT=0を返す。電源供給用の強プルアップは対象外。

100 MHz、整数Quantum 200、刻み2 µs。DQの最初のLowを基準に、リセットLowは500 µs、解放後の観測は70 µs付近、次の操作までHigh側を500 µs確保する。通常スロット70 µs、write-zeroのLowは64 µs、write-one/readのLowは6 µs。readは開始から12 µs付近に取り込む。同期2段の論理サンプルはその境界の2基準クロック前。スレーブとプルアップは読取り時点で所定の論理値を与える。すべての入力系列についてLow駆動時間、解放、完了、コマンド保持、リセットと再受付を検査する。物理的な立上りは未測定。[Analog Devices DS18B20 Rev. 6 p.3, 15–17](https://www.analog.com/media/en/technical-documentation/data-sheets/ds18b20.pdf)
