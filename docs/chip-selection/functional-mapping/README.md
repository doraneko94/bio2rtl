# Functional mapping examples

| Complete digital implementation | Function graph | Numbered pins | Report |
|---|---|---|---|
| Six-bit minimum and maximum, 16 ICs | [Graph](extrema/functional.svg) | [Wiring](extrema/packages.svg) | [HTML](extrema/report.html) |
| Rounded eight-bit history, 14 ICs | [Graph](rounded/functional.svg) | [Wiring](rounded/packages.svg) | [HTML](rounded/report.html) |
| Saturating five-bit tally, 13 ICs | [Graph](tally/functional.svg) | [Wiring](tally/packages.svg) | [HTML](tally/report.html) |

[Proof conditions, alternatives and results for all 44 inputs](../../research-questions/functional-mapping/reconstruction/whole/README.md)

[Two six-bit extrema registers · full circuit](extrema/functional.svg) · [HTML](extrema/report.html) · [JSON](extrema/report.json) · [Machine input](extrema/program.dis)

[Credit controller · full circuit](credits/functional.svg) · [SN74LVC1G08 pins](credits/SN74LVC1G08.svg) · [AVR32DA28 pins](credits/AVR32DA28.svg) · [HTML](credits/report.html) · [JSON](credits/report.json) · [Machine input](credits/program.dis)

The extrema circuit has separate minimum and maximum update equations and a common load signal. In the credit controller the two-input gates and the programmable LUTs can use different cut boundaries. Each partial placement identifies its original word nets, package, numbered pins and residual operations. Original BIO startup, board timing and electrical qualification are assessed independently.

| Input and overview | Functional cells selected in the executable cover | Initialized sampled state and pads |
|---|---|---|
| [Divider by four](divider4.svg) | Event view | NO_SAMPLED_MITER |
| [Periodic output and two counters](parallel.svg) | boolean_and ×1, boolean_xor ×1 | PASS |
| [Six-bit conditional capture](independent-1.svg) | enabled_hold ×1, truth_table ×1 | PASS |
| [Variable duty](pwm.svg) | wrapped_increment ×1 | PASS |
| [Save and clear](window.svg) | boolean_and ×1, enabled_hold ×1, truth_table ×1, wrapped_increment ×1 | PASS |
| [Right-shift history](independent-4.svg) | serial_shift ×1, truth_table ×1 | PASS |
| [Phase-gated right-shift receiver](independent-11.svg) | enabled_hold ×1, nonzero ×1, serial_shift ×1, truth_table ×1 | PASS |
| [Bidirectional saturating inventory](independent-6.svg) | saturating_counter ×1 | PASS |
| [Retriggered pulse](development-6.svg) | nonzero ×1, truth_table ×1 | PASS |
| [Interlocked PWM](development-7.svg) | boolean_and ×1, masked_compare_equal ×1, wrapped_increment ×1 | PASS |
| [Pulse width](meter.svg) | is_zero ×1, nonzero ×1, truth_table ×1 | PASS |
| [Serial receiver and result hold](development-8.svg) | enabled_hold ×2, masked_compare_equal ×1, truth_table ×3 | PASS |
| [I²C GPIO expander](i2c.svg) | Event view | NO_SAMPLED_MITER |
| [4,076-byte filter](filter.svg) | Residual word circuit | Monolithic TIMEOUT, partitioned PASS |

The table counts substitutions in one selected cover. Functions in the event view, older higher-level recognizers and alternative product covers have their own evidence. A retired-read circuit can show a shift equation while the clock-to-pin relation remains open.

Regenerate either full example with `bio2rtl spec program.dis -o build/report`. The offline executable produces HTML, JSON and the overview SVG. The linked functional SVG exports the direct port drawing embedded in that HTML.

[Measured results for all 44 inputs, frozen unit scores and reproduction commands](../../research-questions/functional-mapping/README.md)
