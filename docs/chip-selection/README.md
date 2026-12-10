# Functional circuit examples

| BIO | Signal path to inspect | Report |
|---|---|---|
| Periodic output and two counters | A shared sample event clocks three independent functions; each counter receives a separate falling-edge input. | [Circuit and mappings](parallel/README.md) |
| Six-bit conditional hold | The sampled trigger enables six parallel lanes. A separate stage publishes the previous value. | [Circuit and mappings](hold6/README.md) |
| Variable-duty PWM | A modulo-16 phase counter feeds a comparison with four sampled setting pins. | [Circuit and mappings](pwm/README.md) |
| Pulse-width meter | A 32-bit elapsed count feeds result storage and a selectable byte readout. | [Circuit and mappings](meter/README.md) |

Run `bio2rtl spec docs/chip-selection/meter/meter.dis -o build/meter` to regenerate a report with the recovered source clock. The ordinary CLI embeds the catalog. The diagrams and tables remain available for incomplete placements. Each JSON retains its underlying signal graph, resource assignments, timing evidence and open conditions.

[Eleven functional circuits and the 36-input replay](architecture/README.md) · [Source map](SOURCES.md) · [Graph semantics and reproduction](../BIO2SPEC_SELECTION.md)
