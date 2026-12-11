# divider4 functional architecture

[Executable input](clock_divider_by4.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | divider | open | rising |

Known GPIO count: 2. Retained internal state bits: 32.

| Small IC option | Packages | Coverage |
|---|---:|---|

**SN74HC393 · NO MATCH**

| Property | BIO requirement | Product |
|---|---|---|
| active_edge | rising | falling |
| cycle | 1001 | 10, 0110, 00011110, 0000000111111110 |
| divide_by | 4 | 2, 4, 8, 16 |
| high_fraction | 1/2 | 1/2 |
| prefix |  |  |
| reset_output | 0 | 0 |

| MCU | Status | Implementation | Modeled samples/s |
|---|---|---|---:|
| RP2040 | CONDITIONAL | Allocated peripheral channels | open |
| RP2350A | CONDITIONAL | Allocated peripheral channels | open |
| ATtiny402 | UNDETERMINED | open | open |
| AVR32DA28 | UNDETERMINED | open | open |
| STM32G031K8 | UNDETERMINED | open | open |

The HTML and JSON give resource limits, unassigned operations, timing conditions and sources. Target hardware: NOT_TESTED.
