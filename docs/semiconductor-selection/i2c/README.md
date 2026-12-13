# i2c functional architecture

[Executable input](i2c-gpio-hw.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | i2c_target | 8 | protocol |

Known GPIO count: 4. Retained internal state bits: open.

| Small IC option | Packages | Coverage |
|---|---:|---|
| CD74HC85 ×3 | 3 | PARTIAL |
| TCA9534 | 1 | FUNCTIONAL_ALTERNATIVE |
| MCP23008 | 1 | FUNCTIONAL_ALTERNATIVE |

**TCA9534 · NO MATCH**

| Property | BIO requirement | Product |
|---|---|---|
| address_7bit | 66 | 32, 33, 34, 35, 36, 37, 38, 39 |
| direction_register | 0 | 3 |
| input_register | 2 | 0 |
| output_register | 1 | 1 |
| reset read selector 1 | 0 | 255 |
| reset read selector 2 | 0 | 0 |
| reset read selector 3 | 32 | 255 |

**MCP23008 · NO MATCH**

| Property | BIO requirement | Product |
|---|---|---|
| address_7bit | 66 | 32, 33, 34, 35, 36, 37, 38, 39 |
| direction_register | 0 | 0 |
| input_register | 2 | 9 |
| output_register | 1 | 10 |
| reset read selector 0 | 0 | 255 |
| reset read selector 1 | 0 | 0 |
| reset read selector 2 | 0 | 0 |
| reset read selector 3 | 32 | 0 |

| MCU | Status | Implementation | Modeled samples/s |
|---|---|---|---:|
| AVR32DA28 | DESIGN_CANDIDATE | Hardware I2C target with CPU register service | open |
| STM32G031K8 | DESIGN_CANDIDATE | Hardware I2C target with CPU register service | open |
| RP2040 | DESIGN_CANDIDATE | Hardware I2C target with CPU register service | open |
| RP2350A | DESIGN_CANDIDATE | Hardware I2C target with CPU register service | open |
| ATtiny402 | UNDETERMINED | open | open |

The HTML and JSON give resource limits, unassigned operations, timing conditions and sources. Target hardware: NOT_TESTED.
