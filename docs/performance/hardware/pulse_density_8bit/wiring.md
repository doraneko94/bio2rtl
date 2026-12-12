# pulse_density_8bit

## 端子と基板

Dabaoの数字は基板ヘッダー番号。ULX3Sは85K v3.xのJ1。GNDはDabao 33、J1-4。FPGA起動用resetはJ1-7/A11で、Highでアサート。機能入力RESET_nとは別。

| 信号 | BIO GPIO | Dabao端子 | ULX3S J1 | ECP5端子 |
|---|---:|---:|---:|---|
| LEVEL0 | 16 | 14 | 6 | B11 |
| LEVEL1 | 17 | 12 | 5 | C11 |
| LEVEL2 | 18 | 11 | 8 | A10 |
| LEVEL3 | 19 | 10 | 10 | A9 |
| LEVEL4 | 23 | 9 | 9 | B10 |
| LEVEL5 | 24 | 7 | 12 | B9 |
| LEVEL6 | 26 | 5 | 11 | C10 |
| LEVEL7 | 27 | 4 | 14 | A7 |
| TICK | 1 | 29 | 13 | A8 |
| RESET_n | 2 | 31 | 16 | C8 |
| PDM_OUT | 3 | 32 | 15 | B8 |

## 部品表と番号付き配線

各見出しの部品を1個使用する。表全体で同名の信号を接続する。GPIO番号の機能名は上表に示す。NCは出力開放。3V3とGNDを各パッケージの近くで100 nFによりデカップリングする。

### U1 CD74HC283E

標準選定 CD74HC283E。unsigned sum with carry。[データシート](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | sum1 | 16 | 3V3 |
| 2 | GPIO17 | 15 | GPIO18 |
| 3 | residue1 | 14 | residue2 |
| 4 | sum0 | 13 | sum2 |
| 5 | residue0 | 12 | residue3 |
| 6 | GPIO16 | 11 | GPIO19 |
| 7 | GND | 10 | sum3 |
| 8 | GND | 9 | carry1 |

### U2 CD74HC283E

標準選定 CD74HC283E。unsigned sum with carry。[データシート](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | sum5 | 16 | 3V3 |
| 2 | GPIO24 | 15 | GPIO26 |
| 3 | residue5 | 14 | residue6 |
| 4 | sum4 | 13 | sum6 |
| 5 | residue4 | 12 | residue7 |
| 6 | GPIO23 | 11 | GPIO27 |
| 7 | carry1 | 10 | sum7 |
| 8 | GND | 9 | carry2 |

### U3 SN74HC273N

標準選定 SN74HC273N。feedback state register。[データシート](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | GPIO2 | 20 | 3V3 |
| 2 | residue0 | 19 | residue7 |
| 3 | sum0 | 18 | sum7 |
| 4 | sum1 | 17 | sum6 |
| 5 | residue1 | 16 | residue6 |
| 6 | residue2 | 15 | residue5 |
| 7 | sum2 | 14 | sum5 |
| 8 | sum3 | 13 | sum4 |
| 9 | residue3 | 12 | residue4 |
| 10 | GND | 11 | GPIO1 |

### U4 TC74HC175AP(F)

標準選定 SN74HC175N。registered carry output。[データシート](https://toshiba.semicon-storage.com/info/TC74HC175AP_datasheet_en_20140301.pdf?did=12022&prodName=TC74HC175AP)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | GPIO2 | 16 | 3V3 |
| 2 | GPIO3 | 15 | NC |
| 3 | NC | 14 | NC |
| 4 | carry2 | 13 | GND |
| 5 | GND | 12 | GND |
| 6 | NC | 11 | NC |
| 7 | NC | 10 | NC |
| 8 | GND | 9 | GPIO1 |

## 使用条件

Assert active-low clear with tick low and hold across a sample. Release clear away from tick. Keep the parallel operand stable across the physical edge and BIO acquisition. Allow clock-to-Q, all carry stages, selection and register setup before the next tick. Meet hold and clear recovery; observe after BIO publication.

[共通配線・抵抗・操作手順](../../README.md)
