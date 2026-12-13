# Numbered DIP connections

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

### U2 CD74HC283E

標準選定 CD74HC283E。unsigned sum with carry。[データシート](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | sum1 | 16 | 3V3 |
| 2 | stored1 | 15 | stored2 |
| 3 | residue1 | 14 | residue2 |
| 4 | sum0 | 13 | sum2 |
| 5 | residue0 | 12 | residue3 |
| 6 | stored0 | 11 | stored3 |
| 7 | GND | 10 | sum3 |
| 8 | GND | 9 | carry1 |

### U3 CD74HC283E

標準選定 CD74HC283E。unsigned sum with carry。[データシート](https://www.ti.com/lit/ds/symlink/cd74hc283.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | sum5 | 16 | 3V3 |
| 2 | stored5 | 15 | stored6 |
| 3 | residue5 | 14 | residue6 |
| 4 | sum4 | 13 | sum6 |
| 5 | residue4 | 12 | residue7 |
| 6 | stored4 | 11 | stored7 |
| 7 | carry1 | 10 | sum7 |
| 8 | GND | 9 | carry2 |

### U4 SN74HC273N

標準選定 SN74HC273N。feedback state register。[データシート](https://www.ti.com/lit/ds/symlink/sn74hc273.pdf)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | GPIO11 | 20 | 3V3 |
| 2 | residue0 | 19 | residue7 |
| 3 | sum0 | 18 | sum7 |
| 4 | sum1 | 17 | sum6 |
| 5 | residue1 | 16 | residue6 |
| 6 | residue2 | 15 | residue5 |
| 7 | sum2 | 14 | sum5 |
| 8 | sum3 | 13 | sum4 |
| 9 | residue3 | 12 | residue4 |
| 10 | GND | 11 | GPIO12 |

### U5 TC74HC175AP(F)

標準選定 SN74HC175N。registered carry output。[データシート](https://toshiba.semicon-storage.com/info/TC74HC175AP_datasheet_en_20140301.pdf?did=12022&prodName=TC74HC175AP)

| DIP端子 | 信号 | DIP端子 | 信号 |
|---:|---|---:|---|
| 1 | GPIO11 | 16 | 3V3 |
| 2 | GPIO16 | 15 | NC |
| 3 | NC | 14 | NC |
| 4 | carry2 | 13 | GND |
| 5 | GND | 12 | GND |
| 6 | NC | 11 | NC |
| 7 | NC | 10 | NC |
| 8 | GND | 9 | GPIO12 |
