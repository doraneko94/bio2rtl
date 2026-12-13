# parallel functional architecture

[Executable input](parallel.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | periodic | 1 | quantum |
| F2 | counter | 4 | falling |
| F3 | counter | 4 | falling |

Known GPIO count: 11. Retained internal state bits: 11.

| Small IC option | Packages | Coverage |
|---|---:|---|
| LTC6900 ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×1 | 5 | CONDITIONAL_WHOLE |
| LTC6900 ×1, SN74LV161A ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×2 | 7 | CONDITIONAL_WHOLE |
| LTC6900 ×1, SN74LV161A ×2, SN74LV273A ×1, SN74LVC1G74 ×4 | 8 | CONDITIONAL_WHOLE |
| LTC6900 ×1, SN74HC393 ×1, SN74LV273A ×2, SN74LVC1G74 ×1 | 5 | PARTIAL |
| LTC6900 ×1, SN74HC393 ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×1 | 6 | PARTIAL |
| LTC6900 ×1, SN74HC161 ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×2 | 7 | PARTIAL |
| LTC6900 ×1, SN74HC393 ×1, SN74LV161A ×1, SN74LV273A ×2, SN74LVC1G74 ×2 | 7 | PARTIAL |
| LTC6900 ×1, SN74HC161 ×1, SN74HC393 ×1, SN74LV273A ×2, SN74LVC1G74 ×2 | 7 | PARTIAL |
| LTC6900 ×1, SN74HC161 ×1, SN74LV161A ×1, SN74LV273A ×1, SN74LVC1G74 ×4 | 8 | PARTIAL |
| LTC6900 ×1, SN74HC161 ×2, SN74LV273A ×1, SN74LVC1G74 ×4 | 8 | PARTIAL |
| SN74LVC1G08 ×1 | 1 | PARTIAL |
| SN74LVC08A ×1 | 1 | PARTIAL |
| SN74LVC86A ×1 | 1 | PARTIAL |

| MCU | Status | Implementation | Modeled samples/s |
|---|---|---|---:|
| RP2040 | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 210157 |
| RP2350A | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 144578 |
| AVR32DA28 | UNDETERMINED | open | open |
| STM32G031K8 | UNDETERMINED | open | open |
| ATtiny402 | INSUFFICIENT | Required pads exceed the package GPIO count | open |

The HTML and JSON give resource limits, unassigned operations, timing conditions and sources. Target hardware: NOT_TESTED.
