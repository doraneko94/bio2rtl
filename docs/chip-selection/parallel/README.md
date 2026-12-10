# parallel selection results

[Input](parallel.dis) · [Full HTML](report.html) · [Machine-readable results](report.json)

The table uses the exact allocations and order quantities in the linked evaluation. The sample ceiling is conditional on the timing model; board qualification is NOT_TESTED.

| Implementation | Parts | Modeled ceiling (samples/s) | Complete BOM (100 of each SKU) |
|---|---|---:|---:|
| PWM sample strobe and full-speed PIO | RP2040 ×1 | 3750000 | USD 4.88790 |
| Synchronous PWM output and PWM-strobed PIO | RP2040 ×1 | 3750000 | USD 4.88790 |
| PWM sample strobe and full-speed PIO | RP2350A ×1 | 3750000 | USD 5.46180 |
| Synchronous PWM output and PWM-strobed PIO | RP2350A ×1 | 3750000 | USD 5.46180 |
| Exclusive CPU with SRAM service and SysTick | RP2040 ×1 | 1034482 | USD 3.12250 |
| Exclusive CPU with SRAM service and SysTick | RP2350A ×1 | 983606 | USD 3.69640 |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LVC1G74 ×2 | 3750000 | Unquoted |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LVC1G74 ×2 | 3750000 | Unquoted |
| shared-clock register packages | LTC6900 ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×1 | 10000000 | Unquoted |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Unquoted |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Unquoted |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Unquoted |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV393A ×1, SN74LVC1G74 ×5 | 3750000 | Unquoted |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×17, SN74LV273A ×3, SN74LVC1G74 ×1, SN74LVC574A ×2 | 8333333 | USD 17.18360 |
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | Unevaluated | USD 4.88790 |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | Unevaluated | USD 5.46180 |
| Sampled circuit partition | RP2040 ×1 | Unevaluated | USD 4.88790 |
| Sampled circuit partition | RP2350A ×1 | Unevaluated | USD 5.46180 |
| shared-clock register packages | LTC6900 ×1, SN74LV161A ×1, SN74LV273A ×2, SN74LV393A ×1, SN74LVC1G74 ×2 | Unevaluated | Unquoted |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | Unevaluated | Unquoted |
| PWM strobe, PIO and external logic | RP2040 ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | Unevaluated | Unquoted |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | Unevaluated | Unquoted |
| PWM strobe, PIO and external logic | RP2350A ×1, SN74LV161A ×1, SN74LVC1G74 ×5 | Unevaluated | Unquoted |
| shared-clock register packages | LTC6900 ×1, SN74LV161A ×2, SN74LV273A ×1, SN74LVC1G74 ×4 | Unevaluated | Unquoted |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×14, SN74LV273A ×3, SN74LVC1G74 ×1, SN74LVC574A ×2 | Unevaluated | USD 15.47210 |

## Purchase-price screening by requested sample rate

Each price leader still requires an exact setting on its clock grid. See the full report for alternatives, pin timing and incomplete quotes.

| Requested samples/s | Lowest complete BOM in each comparable basket |
|---|---|
| 1–7 | None priced and eligible |
| 8–14 | RP2040 ×1 |
| 15–4999 | RP2040 ×1 |
| 5000–49999 | RP2040 ×1 |
| 50000–99999 | RP2040 ×1 |
| 100000–100000 | RP2040 ×1 |
| 100001–499999 | RP2040 ×1 |
| 500000–983606 | RP2040 ×1 |
| 983607–999999 | RP2040 ×1 |
| 1000000–1000000 | RP2040 ×1 |
| 1000001–1034482 | RP2040 ×1 |
| 1034483–3750000 | RP2040 ×1 / RP2040 ×1 |
| 3750001–8333333 | None priced and eligible |
| 8333334–9999999 | None priced and eligible |
| 10000000–10000000 | None priced and eligible |
| 10000001–above | None priced and eligible |
