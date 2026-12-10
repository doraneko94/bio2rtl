# hold6 functional architecture

[Executable input](program.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| n22 | comparator | 1 | sample |
| n24 | comparator | 1 | sample |
| n25 | edge detector | 1 | sample |
| w10 | enabled data register | 6 | falling |
| w12 | register | 1 | sample |
| w16 | register | 6 | sample |
| w17 | register | 0 | sample |

| Placement | Parts | Modeled samples/s | Scope |
|---|---|---:|---|
| Discrete sampled capture with registered publication | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×5, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | 10000000 | Quantified prototype |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×7, SN74LV273A ×2, SN74LVC1G74 ×1, SN74LVC574A ×1 | 10000000 | Quantified prototype |
| Discrete sampled capture with registered publication | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×3, SN74LV273A ×1, SN74LVC1G74 ×1, SN74LVC574A ×1 | open | Hold closure requires a board change or measured delay |
| Observable logic in shared-select packages | LTC6900 ×1, MCP100T-300I/TT ×1, SN74LV157A ×5, SN74LV273A ×2, SN74LVC1G74 ×1, SN74LVC574A ×1 | open | Hold closure requires a board change or measured delay |
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | 290556 | Quantified prototype |
| PWM strobe and parallel capture register | RP2040 ×1 | 3750000 | Quantified prototype |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | 201342 | Quantified prototype |
| PWM strobe and parallel capture register | RP2350A ×1 | 3750000 | Quantified prototype |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |

The report includes operating bands, exact timer settings, unassigned behavior and physical connections. Physical test status: NOT_TESTED.
