# saturating_integrator_8bit

## 端子と基板

Dabaoの数字は基板ヘッダー番号。ULX3Sは85K v3.xのJ1。GNDはDabao 33、J1-4。FPGA起動用resetはJ1-7/A11で、Highでアサート。機能入力RESET_nとは別。

| 信号 | BIO GPIO | Dabao端子 | ULX3S J1 | ECP5端子 |
|---|---:|---:|---:|---|
| DELTA0 | 16 | 14 | 6 | B11 |
| DELTA1 | 17 | 12 | 5 | C11 |
| DELTA2 | 18 | 11 | 8 | A10 |
| DELTA3 | 19 | 10 | 10 | A9 |
| DELTA4 | 23 | 9 | 9 | B10 |
| DELTA5 | 24 | 7 | 12 | B9 |
| DELTA6 | 26 | 5 | 11 | C10 |
| DELTA7 | 27 | 4 | 14 | A7 |
| TICK | 1 | 29 | 13 | A8 |
| RESET_n | 2 | 31 | 16 | C8 |
| TOTAL0 | 3 | 32 | 15 | B8 |
| TOTAL1 | 4 | 34 | 18 | C6 |
| TOTAL2 | 5 | 35 | 17 | C7 |
| TOTAL3 | 12 | 26 | 24 | A6 |
| TOTAL4 | 6 | 未引出し | 23 | B6 |
| TOTAL5 | 7 | 未引出し | 26 | A4 |
| TOTAL6 | 8 | 未引出し | 25 | A5 |
| TOTAL7 | 9 | 未引出し | 28 | A2 |

## 部品表と番号付き配線

各見出しの部品を1個使用する。表全体で同名の信号を接続する。GPIO番号の機能名は上表に示す。NCは出力開放。3V3とGNDを各パッケージの近くで100 nFによりデカップリングする。

### U1 CD74HC283E

標準選定 CD74HC283E。unsigned sum with carry。[データシート](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | sum1 | 16 | 3V3 |
| 2 | GPIO17 | 15 | GPIO18 |
| 3 | GPIO4 | 14 | GPIO5 |
| 4 | sum0 | 13 | sum2 |
| 5 | GPIO3 | 12 | GPIO12 |
| 6 | GPIO16 | 11 | GPIO19 |
| 7 | GND | 10 | sum3 |
| 8 | GND | 9 | carry1 |

### U2 CD74HC283E

標準選定 CD74HC283E。unsigned sum with carry。[データシート](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | sum5 | 16 | 3V3 |
| 2 | GPIO24 | 15 | GPIO26 |
| 3 | GPIO7 | 14 | GPIO8 |
| 4 | sum4 | 13 | sum6 |
| 5 | GPIO6 | 12 | GPIO9 |
| 6 | GPIO23 | 11 | GPIO27 |
| 7 | carry1 | 10 | sum7 |
| 8 | GND | 9 | carry2 |

### U3 TC74HC157AP(F)

標準選定 SN74HC157N。select unsigned sum or all ones。[データシート](https://toshiba.semicon-storage.com/info/TC74HC157AP_datasheet_en_20140301.pdf?did=10768&prodName=TC74HC157AP)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | carry2 | 16 | 3V3 |
| 2 | sum0 | 15 | GND |
| 3 | 3V3 | 14 | sum3 |
| 4 | limited0 | 13 | 3V3 |
| 5 | sum1 | 12 | limited3 |
| 6 | 3V3 | 11 | sum2 |
| 7 | limited1 | 10 | 3V3 |
| 8 | GND | 9 | limited2 |

### U4 TC74HC157AP(F)

標準選定 SN74HC157N。select unsigned sum or all ones。[データシート](https://toshiba.semicon-storage.com/info/TC74HC157AP_datasheet_en_20140301.pdf?did=10768&prodName=TC74HC157AP)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | carry2 | 16 | 3V3 |
| 2 | sum4 | 15 | GND |
| 3 | 3V3 | 14 | sum7 |
| 4 | limited4 | 13 | 3V3 |
| 5 | sum5 | 12 | limited7 |
| 6 | 3V3 | 11 | sum6 |
| 7 | limited5 | 10 | 3V3 |
| 8 | GND | 9 | limited6 |

### U5 SN74HC273N

標準選定 SN74HC273N。feedback state register。[データシート](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | GPIO2 | 20 | 3V3 |
| 2 | GPIO3 | 19 | GPIO9 |
| 3 | limited0 | 18 | limited7 |
| 4 | limited1 | 17 | limited6 |
| 5 | GPIO4 | 16 | GPIO8 |
| 6 | GPIO5 | 15 | GPIO7 |
| 7 | limited2 | 14 | limited5 |
| 8 | limited3 | 13 | limited4 |
| 9 | GPIO12 | 12 | GPIO6 |
| 10 | GND | 11 | GPIO1 |

## 使用条件

Assert active-low clear with tick low and hold across a sample. Release clear away from tick. Keep the parallel operand stable across the physical edge and BIO acquisition. Allow clock-to-Q, all carry stages, selection and register setup before the next tick. Meet hold and clear recovery; observe after BIO publication.

[共通配線・抵抗・操作手順](../../README.md)
