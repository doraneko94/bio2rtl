# Project TOML — Generic Ver.1

For the [two hackathon demos](../README.md#demo-bio2spec), `bio2rtl spec` only needs the executable listing. For `check`, `build` and `deploy`, use `-c` to select the intended project explicitly. Automatic lookup uses `bio2rtl.toml`.

| Design | Configuration | Clock and input sampling |
|---|---|---|
| Counter, ULX3S core | [fpga/project.toml](../examples/counter_capture_8bit/fpga/project.toml) | `sample-equivalent`. The wrapper supplies the samples. |
| Counter, timed implementation | [project.toml](../examples/counter_capture_8bit/project.toml) | `timing-equivalent`, 25 MHz divided by 1,250 (50 µs) |
| Serial PDM, timed implementation and ULX3S core | [project.toml](../examples/serial_pdm_8bit/project.toml) | `timing-equivalent`, 25 MHz divided by 512 (20.48 µs) |

The timed deployments require [independent evidence for the selected project](../README.md#rebuild). The separate 50 kHz Dabao test uses live GPIO reads.

## Minimal full-chip project

```toml
schema = "bio2rtl-project-v1.1"
program = "i2c-gpio-hw.dis"
name = "i2c_gpio_2bit"

[[io]]
name = "SCL"
gpio = 16
support = "direct"

[[io]]
name = "SDA"
gpio = 17
support = "sda_io"

[[io]]
name = "GPIO0"
gpio = 18
support = "gpio_io"

[[io]]
name = "GPIO1"
gpio = 19
support = "gpio_io"

[clock]
mode = "io_edges"
source = "SCL"

[physical_support]
technology = "TR-1um"
```

## Supported fields

- `schema`: must currently be `bio2rtl-project-v1.1`
- `program`: `.dis` filename
- `name`: generated project/module basename
- `[[io]].name`: user-visible external pin name
- `[[io]].gpio`: Baochip BIO GPIO number
- `[[io]].support`: optional physical support constraint: `auto`, `direct`, `sda_io`, `gpio_io`, or `gpio_o`; omitted means `auto`
- `[clock].mode` accepts `io_edges` or `event-equivalent` for event-driven designs, `sample-equivalent` for a sequence of input samples and `timing-equivalent` for supported clocked designs, including the two demos. The `cycle-equivalent` GPIO profile requires an external reference clock and a declared boot sequence.
- `[clock].source` names a declared GPIO for event-driven designs or a separate external clock input for PWM or clocked GPIO.
- `[physical_support].technology`: currently only `TR-1um`

`[physical_support]` is optional. When omitted, bio2rtl still targets TR-1um standard cells for the core, but does not resolve or instantiate POR/I/O support recipes and does not emit a full-chip wrapper.

Power pins are fixed to `VDD` and `VSS` for the current TR-1um backend.

The user TOML does not contain compiler-internal nets or recipe bindings. `gpio_o` is accepted only when the recovered GPIO needs no readback; incompatible support selections fail closed.

Use `[timing.inputs.PIN]` to retain a pin’s minimum High/Low, setup and hold requirements in picoseconds. The checked PWM fixture includes the reference frequency, raw Quantum setting, required period, High time, startup phase and deadline. [Complete PWM configuration](../tests/timing/fixed_pwm/bio2rtl.toml)

For `[timing.cycle_gpio]`, bind `input` and `output` to two declared GPIO names, and select `host = "core0_apb_boot_then_idle"`. Set `bio_clock_hz = 1000000`, an explicit `gpio_sync_bypass_mask` and `tolerance_ps = 0` in `[timing]`. The dedicated core exposes output data and a separate active-high output enable. `reset` initializes the circuit to cold power-on. `bio_reset` drives subsequent chip resets after boot. [Complete cycle GPIO configuration](../tests/timing/cycle_counter/bio2rtl.toml)

For `[timing.sample_filter]`, bind `input` and `output` to the GPIOs, set `consecutive_samples` (1 through 255) and `first_drive_by_cycles` (positive). Use `timing-equivalent`, an external 1 MHz clock, `gpio_sync_bypass_mask = 0`, a positive integer divider in the upper 16 bits of `quantum_divider_raw` and `tolerance_ps = 0`. Both GPIO paths snap to core 0. Low drive starts the sampling sequence. After N consecutive equal samples, the accepted value appears at the pad on the next Quantum boundary. Each build checks the executable against the requested timing and pin behavior. [Complete filter configuration](../tests/timing/noise_filter/bio2rtl.toml)

In an initialized `sample-equivalent` project, `[timing].word_implementation` accepts `"combinational"` (default), `"simplified"` (combinational live-word cone) and `"shared"` (word operators reused over several reference clock edges). The shared implementation requires at least `operator_clocks + 2` clocks between input strobes. The emitted `schedule.json` records the exact bound for the listing. [Measured examples and interface](word-scheduling/README.md)

The integer-divider, snapped `timing-equivalent` profile also accepts `word_implementation = "shared"`. It uses the same reference clock, divider and two input synchronizer stages as the combinational timing profile. A strict deploy checks the CPU return deadline and the shared binding independently. Set `sampled_divider_restart = true` for the standard conditional startup relation. The report records the first accepted snap, bank commit, publication and evidence hashes. Large word partitions can use Z3 beside the proof Yosys executable or on PATH. [Reproduction and scope](shared-timing/README.md)
