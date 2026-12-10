# meter selection results

[Input](meter.dis) · [Full HTML](report.html) · [Machine-readable results](report.json)

The table uses the exact allocations and order quantities in the linked evaluation. The sample ceiling is conditional on the timing model; board qualification is NOT_TESTED.

| Implementation | Parts | Modeled ceiling (samples/s) | Complete BOM (100 of each SKU) |
|---|---|---:|---:|
| Exclusive CPU with SRAM service and SysTick | RP2040 ×1 | 1363636 | USD 3.12250 |
| Exclusive CPU with SRAM service and SysTick | RP2350A ×1 | 1153846 | USD 3.69640 |
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | Unevaluated | USD 4.88790 |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | Unevaluated | USD 5.46180 |
| Sampled circuit partition | RP2040 ×1 | Unevaluated | USD 4.88790 |
| Sampled circuit partition | RP2350A ×1 | Unevaluated | USD 5.46180 |

## Purchase-price screening by requested sample rate

Each price leader still requires an exact setting on its clock grid. See the full report for alternatives, pin timing and incomplete quotes.

| Requested samples/s | Lowest complete BOM in each comparable basket |
|---|---|
| 1–7 | None priced and eligible |
| 8–1153846 | RP2040 ×1 |
| 1153847–1363636 | RP2040 ×1 |
| 1363637–above | None priced and eligible |
