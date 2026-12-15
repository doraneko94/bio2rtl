# Project settings

Start with `bio2rtl spec counter.dis` or `bio2rtl deploy counter.dis`. In a listing-only directory, deploy emits the supported Quantum transfer with ports `clk`, `restart`, `sample_enable`, `sampled_gpio`, `pad_data` and `pad_oe`. The caller supplies synchronized samples. Inspection of the decoded word transfer recovers the read mask, GPIO drive masks, edge and state updates, initialization at the sample boundary and Quantum loop. The spec report exposes the recognized functions, detailed conditions and residual behavior.

## Quantum-sampled projects

```toml
mode = "timing-equivalent"
clock_hz = 25000000
divider = 1250
```

| Field | Effect and reason to supply it | When omitted |
|---|---|---|
| `mode` | Choose the required equivalence. Timed RTL samples and publishes on the proved clock schedule. A listing does not encode the user's guarantee. | `sample-equivalent` for a supported snapped loop |
| `clock_hz` | Actual positive BIO reference frequency in Hz. The host and board determine it. Required for clocked mapping, board and timing checks. | Unknown. The externally enabled core has no fixed frequency. |
| `divider` | Integer reference clocks per Quantum, 2–65535. The host programs this register. Internally encoded as `divider << 16`. The startup and CPU deadline proofs can require a longer period. | Unknown. The portable combinational transfer advances on the external enable. |
| `word_implementation` | `shared` schedules transfer operations across clocks and requires a checked strobe interval. `simplified` selects the reduced combinational graph. Resource binding is a target implementation choice. | `combinational` |
| `name` | Optional project identifier for output paths and mapped modules. Machine instructions do not name the design. | Sanitized input filename stem, independent of its directory |
| `[pins]` | Optional names for recovered GPIOs, for example `GPIO1 = "COUNT"`. These labels appear in reports and mapped interfaces. Instructions contain pin numbers. | Each used pin is named `GPIO<n>`. Other pins may keep their defaults. |

### FPGA ports and clock

```toml
mode = "sample-equivalent"
clock_hz = 25000000
divider = 500

[inputs]
COUNT = 1
CAPTURE = 2
RESET = 3
[outputs]
led = [16, 17, 18, 19, 23, 24, 26, 27]
```

Either port table requests a complete FPGA top named for the project. Describe every observed input and every driven output exactly once. An integer selects one BIO GPIO (0–31); arrays describe vector lanes in least-significant-bit-first order. Use distinct SystemVerilog identifiers. The compiler checks direction and rejects dynamic OE and readback on driven pads. Use the portable core to access those pads' separate DATA and OE. Optional `[pins]` aliases must agree with the named ports.

Supply the actual oscillator frequency and integer divider. On FPGA the first rising edge initializes the functional core; a two-stage synchronizer feeds an integer sample strobe. Functional RESET inputs follow the same sampled path as other data. Pass just `core.sv` to synthesis and assign the top's ports in the LPF. Without these tables the externally enabled sample interface remains available. The built-in `--board` profile supplies its own pin assignment; use it separately.

TR-1um accepts the same file and uses an explicit active-high chip reset. Inspect `core_interface_inferred.json`: buses are scalarized with a lane suffix and outputs export both `_O` and `_OE`. The reset is `RESET`, or `chip_reset` when a functional input is already named RESET. [Port assignments and switching between targets](practical/replacement-demo.md)

The compact timed profile assumes core-zero input and output snap, divider restart aligned with reset, two input synchronizer stages (bypass mask zero), a common `time_ref` and zero allowed timing error. The host must establish those conditions. The deployed report records settings and their sources. Electrical conditions, power-on behavior and board pin connections require separate evidence. The [counter](../examples/counter_capture_8bit/timing.toml) uses 1,250 edges at 25 MHz (50 µs), the [serial PDM](../examples/serial_pdm_8bit/timing.toml) uses 512 (20.48 µs). Both require the [independent timing proof](REBUILD.md#timed). Their 50 kHz Dabao loader setting describes a separate trial.

Use `-c FILE` to select a project. Otherwise, discovery checks for `bio2rtl.toml` beside the listing and then in the working directory. For `spec`, a discovered detailed project naming a different listing supplies no host clock. An explicit mismatched project produces an error. A file containing only names and pin aliases labels the analysis without specifying a clock contract. The demo's `project.toml` is opt-in. Both examples retain `program.dis` for earlier replay commands. Each quick-start listing is byte-identical to its own demo's `program.dis`.

## Detailed configuration

Existing schema v1.1 projects retain their explicit contract. Use this form for an external event clock, named physical support cells, or specialized timing requirements. See the [CLI reference](CLI.md).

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

### Autonomous and polling GPIO

For a single autonomously driven output, the detailed
[`clock.toml`](../tests/timing/portable_gpio/clock.toml) declares the pad,
reference clock, exact width/period and first-rise deadline. Without a
Quantum divider this selects immediate publication. A reachable closed
instruction orbit, stable pad direction in its periodic suffix and a repeated
official digital state are required. `period_cycles` and `high_cycles`
are independently checked requirements. The design is derived from the
official pad sequence. A supplied integer Quantum selects the snapped
autonomous profile with its existing 1 MHz reference-clock restriction.

For one live input and one polled output, [invert.toml](../tests/timing/portable_gpio/invert.toml)
specifies an explicit cold-boot and idle-host environment with a 1 MHz FCLK.
The external input and runtime chip reset can change on each modeled half-clock.
These are opt-in contracts for `build` and `deploy`.
