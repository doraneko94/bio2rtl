# parallel functional architecture

[Executable input](parallel.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | periodic | 1 | quantum |
| F2 | counter | 4 | falling |
| F3 | counter | 4 | falling |

| Placement | Parts | Modeled samples/s | Scope |
|---|---|---:|---|
| shared-clock register packages | LTC6900 ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×1 | 10000000 | Quantified prototype |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×17, SN74LV273A ×3, SN74LVC1G74 ×1, SN74LVC574A ×2 | 8333333 | Quantified prototype |
| shared-clock register packages | LTC6900 ×1, SN74LV161A ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×2 | open | Service timing open |
| shared-clock register packages | LTC6900 ×1, SN74LV161A ×2, SN74LV273A ×1, SN74LVC1G74 ×4 | open | Service timing open |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×14, SN74LV273A ×3, SN74LVC1G74 ×1, SN74LVC574A ×2 | open | Hold closure requires a board change or measured delay |
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | 210157 | Quantified prototype |
| PWM sample strobe and full-speed PIO | RP2040 ×1 | 3750000 | Quantified prototype |
| Synchronous PWM output and PWM-strobed PIO | RP2040 ×1 | 3750000 | Quantified prototype |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | 144578 | Quantified prototype |
| PWM sample strobe and full-speed PIO | RP2350A ×1 | 3750000 | Quantified prototype |
| Synchronous PWM output and PWM-strobed PIO | RP2350A ×1 | 3750000 | Quantified prototype |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LVC1G74 ×2 | 3750000 | Quantified prototype |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LVC1G74 ×2 | 3750000 | Quantified prototype |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Quantified prototype |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Quantified prototype |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Quantified prototype |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Quantified prototype |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | open | Service timing open |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | open | Service timing open |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | open | Service timing open |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | open | Service timing open |

The report includes operating bands, exact timer settings, unassigned behavior and physical connections. Physical test status: NOT_TESTED.
