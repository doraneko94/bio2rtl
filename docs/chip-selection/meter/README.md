# meter functional architecture

[Executable input](meter.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | pulse_width | 32 | sampled high level |

Known GPIO count: 12. Retained internal state bits: 64.

| Small IC option | Packages | Coverage |
|---|---:|---|
| SN74LVC1G08 ×1 | 1 | PARTIAL |
| SN74LVC08A ×1 | 1 | PARTIAL |
| SN74LVC86A ×1 | 1 | PARTIAL |

| MCU | Status | Implementation | Modeled samples/s |
|---|---|---|---:|
| RP2040 | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 201005 |
| RP2350A | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 138728 |
| AVR32DA28 | UNDETERMINED | open | open |
| STM32G031K8 | UNDETERMINED | open | open |
| ATtiny402 | INSUFFICIENT | Required pads exceed the package GPIO count | open |

The HTML and JSON give resource limits, unassigned operations, timing conditions and sources. Target hardware: NOT_TESTED.
