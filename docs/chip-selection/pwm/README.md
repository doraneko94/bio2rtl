# pwm functional architecture

[Executable input](program.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | configured_pwm | 4 | quantum |

Known GPIO count: 5. Retained internal state bits: 4.

| Small IC option | Packages | Coverage |
|---|---:|---|

| MCU | Status | Implementation | Modeled samples/s |
|---|---|---|---:|
| AVR32DA28 | CONDITIONAL | Timer-paced CPU on a single GPIO port | 12738 |
| STM32G031K8 | CONDITIONAL | Timer-paced CPU on a single GPIO port | 30303 |
| RP2040 | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 425531 |
| RP2350A | CONDITIONAL | CPU sampled transfer with PWM wrap polling | 294117 |
| ATtiny402 | UNDETERMINED | open | open |

The HTML and JSON give resource limits, unassigned operations, timing conditions and sources. Target hardware: NOT_TESTED.
