# pwm functional architecture

[Executable input](program.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | configured_pwm | 4 | quantum |

| Placement | Parts | Modeled samples/s | Scope |
|---|---|---:|---|
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×12, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | 7407407 | Quantified prototype |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×11, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | open | Hold closure requires a board change or measured delay |
| Timer-paced CPU on a single GPIO port | AVR32DA28 ×1 | 12738 | Quantified prototype |
| Timer-paced CPU on a single GPIO port | STM32G031K8 ×1 | 30303 | Quantified prototype |
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | 425531 | Quantified prototype |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | 294117 | Quantified prototype |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |

The report includes operating bands, exact timer settings, unassigned behavior and physical connections. Physical test status: NOT_TESTED.
