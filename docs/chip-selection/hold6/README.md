# 1 functional architecture

[Executable input](program.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| w10 | enabled data register | 6 | falling |
| w12 | register | 1 | sample |
| w16 | register | 6 | sample |
| w17 | register | 0 | sample |

Known GPIO count: 13. Retained internal state bits: 7.

| Small IC option | Packages | Coverage |
|---|---:|---|
| SN74LV157A ×2, SN74LV273A ×1 | 3 | PARTIAL |
| SN74LV157A ×2, SN74LV273A ×1 | 3 | PARTIAL |
| LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×3, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | 8 | PARTIAL |
| SN74LVC1G08 ×1 | 1 | PARTIAL |
| SN74LVC00A ×1 | 1 | PARTIAL |
| SN74LVC08A ×1 | 1 | PARTIAL |

| MCU | Status | Implementation | Modeled samples/s |
|---|---|---|---:|
| RP2040 | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 290556 |
| RP2350A | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 201342 |
| AVR32DA28 | UNDETERMINED | open | open |
| STM32G031K8 | UNDETERMINED | open | open |
| ATtiny402 | INSUFFICIENT | Required pads exceed the package GPIO count | open |

The HTML and JSON give resource limits, unassigned operations, timing conditions and sources. Target hardware: NOT_TESTED.
