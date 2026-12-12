# serial_mailbox_8bit

## 端子と基板

Dabaoの数字は基板ヘッダー番号。ULX3Sは85K v3.xのJ1。GNDはDabao 33、J1-4。FPGA起動用resetはJ1-7/A11で、Highでアサート。機能入力RESET_nとは別。

| 信号 | BIO GPIO | Dabao端子 | ULX3S J1 | ECP5端子 |
|---|---:|---:|---:|---|
| RX_DATA | 1 | 29 | 6 | B11 |
| RX_CLK | 2 | 31 | 5 | C11 |
| COMMIT | 3 | 32 | 8 | A10 |
| LOAD_TX_n | 11 | 27 | 10 | A9 |
| TX_CLK | 12 | 26 | 9 | B10 |
| TX_DATA | 16 | 14 | 12 | B9 |

## 部品表と番号付き配線

各見出しの部品を1個使用する。表全体で同名の信号を接続する。GPIO番号の機能名は上表に示す。NCは出力開放。3V3とGNDを各パッケージの近くで100 nFによりデカップリングする。

### U1 TC74HC595AP(F)

標準選定 SN74HC595N。receive shift and independent parallel storage。[データシート](https://toshiba.semicon-storage.com/info/TC74HC595AP_datasheet_en_20140301.pdf?did=16512&prodName=TC74HC595AP)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | stored1 | 16 | 3V3 |
| 2 | stored2 | 15 | stored0 |
| 3 | stored3 | 14 | GPIO1 |
| 4 | stored4 | 13 | GND |
| 5 | stored5 | 12 | GPIO3 |
| 6 | stored6 | 11 | GPIO2 |
| 7 | stored7 | 10 | 3V3 |
| 8 | GND | 9 | NC |

### U2 TC74HC165AP(F)

標準選定 SN74HC165N。parallel snapshot and zero-filled serial readout。[データシート](https://toshiba.semicon-storage.com/info/TC74HC165AP_datasheet_en_20140301.pdf?did=11268&prodName=TC74HC165AP)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | GPIO11 | 16 | 3V3 |
| 2 | GPIO12 | 15 | GND |
| 3 | stored4 | 14 | stored3 |
| 4 | stored5 | 13 | stored2 |
| 5 | stored6 | 12 | stored1 |
| 6 | stored7 | 11 | stored0 |
| 7 | NC | 10 | GND |
| 8 | GND | 9 | GPIO16 |

## 使用条件

Train with one full word of serial zeros, then store and load. Present stable serial data before receive. Separate store from receive and the parallel-load window. Release load with read clock low. Observe the high stage before each rising read clock. Receive and read may shift together. Hold each input level across a BIO sample and observe after publication.

[共通配線・抵抗・操作手順](../../README.md)
