# meter functional architecture

[Executable input](meter.dis) · [HTML report](report.html) · [JSON](report.json)

![Functional circuit](architecture.svg)

| Instance | Circuit | Width | Edge |
|---|---|---:|---|
| F1 | pulse_width | 32 | sampled high level |

| Placement | Parts | Modeled samples/s | Scope |
|---|---|---:|---|
| CPU sampled transfer with PWM wrap polling | RP2040 ×1 | 201005 | Source sample throughput covered |
| CPU sampled transfer with PWM wrap polling | RP2350A ×1 | 138728 | Source sample throughput covered |
| Sampled circuit partition | RP2040 ×1 | open | Service timing open |
| Sampled circuit partition | RP2350A ×1 | open | Service timing open |

The report includes operating bands, exact timer settings, unassigned behavior and physical connections. Physical test status: NOT_TESTED.
