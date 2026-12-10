# pwm selection results

[Input](program.dis) · [Full HTML](report.html) · [Machine-readable results](report.json)

The table uses the exact allocations and order quantities in the linked evaluation. The sample ceiling is conditional on the timing model; board qualification is NOT_TESTED.

| Implementation | Parts | Modeled ceiling (samples/s) | Complete BOM (100 of each SKU) |
|---|---|---:|---:|
| Exclusive CPU with SRAM service and SysTick | RP2040 ×1 | 2000000 | USD 3.12250 |
| Exclusive CPU with SRAM service and SysTick | RP2350A ×1 | 1518987 | USD 3.69640 |
| Timer-paced CPU on a single GPIO port | STM32G031K8 ×1 | 164948 | USD 1.65890 |
| Timer-paced CPU on a single GPIO port | AVR32DA28 ×1 | 25806 | USD 1.29940 |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×12, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | 7407407 | USD 12.89450 |
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | Unevaluated | USD 4.88790 |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | Unevaluated | USD 5.46180 |
| Sampled circuit partition | RP2040 ×1 | Unevaluated | USD 4.88790 |
| Sampled circuit partition | RP2350A ×1 | Unevaluated | USD 5.46180 |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×11, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | Unevaluated | USD 12.32400 |

## Purchase-price screening by requested sample rate

Each price leader still requires an exact setting on its clock grid. See the full report for alternatives, pin timing and incomplete quotes.

| Requested samples/s | Lowest complete BOM in each comparable basket |
|---|---|
| 1–7 | None priced and eligible |
| 8–61 | RP2040 ×1 |
| 62–244 | AVR32DA28 ×1 |
| 245–4999 | AVR32DA28 ×1 |
| 5000–25806 | AVR32DA28 ×1 |
| 25807–49999 | STM32G031K8 ×1 |
| 50000–99999 | STM32G031K8 ×1 |
| 100000–100000 | STM32G031K8 ×1 |
| 100001–164948 | STM32G031K8 ×1 |
| 164949–499999 | RP2040 ×1 |
| 500000–999999 | RP2040 ×1 |
| 1000000–1000000 | RP2040 ×1 |
| 1000001–1518987 | RP2040 ×1 |
| 1518988–2000000 | RP2040 ×1 |
| 2000001–7407407 | None priced and eligible |
| 7407408–above | None priced and eligible |
