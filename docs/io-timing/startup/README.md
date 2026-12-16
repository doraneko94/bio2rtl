# Reset to first snapped GPIO transaction

An application that controls the core-zero divider restart may request the strict timing profile below. Existing projects retain their selected time origin. The input `reset` on `sampled_loop` is the integration reset for this circuit. A RESET function implemented on a BIO GPIO remains a sampled program input.

```toml
[timing]
quantum_sampled = true
sampled_divider_restart = true
bio_clock_hz = 25000000
quantum_divider_raw = 33554432
gpio_sync_bypass_mask = 0
tolerance_ps = 0
```

Use this with `[clock].mode="timing-equivalent"`. Let R denote the last ACLK rising edge with the official divider reset asserted. The generated circuit must also be held in reset through R and released before R+1. The configured integer Q must be stable. Core zero owns the selected snapped banks. No other core, override or host writer may change the pads. This proof models digital clock edges. Clock distribution, power-on bias and metastability affect the physical pins.

| ACLK edge | Registered official divider and I/O | Dedicated RTL |
|---|---|---|
| Through R | Host loads only IMEM0, configures Q and synchronized/snapped I/O, then starts core zero with divider restart. Previously released DATA/OE and zero staging at the early capture are required. | Reset phase and both published banks to zero. Restore only the live-state projection at the end of the decoded prefix. |
| R+2 | Startup strobe samples the input and publishes the still-empty stage. The CPU has not consumed this sample in the qualified sequence. | Pins remain released. Both GPIO synchronizer stages run. |
| R+Q+3 | The first functional snap publishes the pre-loop stage and samples the *preceding* second synchronizer stage. The CPU must already be parked at its explicit wait. | Publish the boot stage and compute the first recurrence from the synchronized input. |
| R+2Q+3 and every Q thereafter | The next capture publishes the stage from the previous transaction. | Update the published and staged banks on the same edge. |

The project setting preserves the `time_ref, reset, gpio_sample, data, oe` interface. A single phase counter and a flag indicating completion of its first period schedule the datapath. Constant program OE can still require sequential output qualification during startup. The integration reset has no instruction RAM or host bus interface.

## Proof boundary

The report lists the numbered live slots whose entries in the seed are meaningful. Slots 1–15 are GPRs, 16 is staged DATA, 17 is staged OE and 18 is the write mask. The prefix starts with unconstrained incoming GPRs and reset values for the stage and mask. Constant propagation proposes live values, a SAT miter checks the original decoded transfer, and the official per-instruction proofs bound every path from PC zero to the wait. A live boot value dependent on uninitialized storage is unsupported. Programs may use arbitrary external input at the first functional snap.

The CPU proof starts with arbitrary controller and registered response bits. Three consecutive effective CPU **and** RAM reset edges with halt low before the last edge establish the idle response premise. From a reset transition ending idle the PC-zero cutpoint follows within the 12-step CPU miter. The report gives the maximum advancing clocks from that cutpoint to the first park and the latest allowed PC-zero entry relative to R. Two synchronizer stages must have acquired common pins by the first functional snap. The divider, portable pin induction, decoded transfers and physical map each have their own proof. The complete host/APB sequence is exercised on the default two-state Verilated model; arbitrary power-on states of the entire four-core SoC remain outside this evidence. L4 is UNKNOWN.

## Reproduce

Work in the repository root. Use the pinned bio-sim checkout and the same Rust/EDA tools as the [initialized timing qualification](../README.md). The simulator build directory must contain the stock APB objects built with Verilator 5.020 and the generated internal names used by the observer. The upstream simulator build supplies its JSON header. Development tools include RV32 GNU binutils, Yosys, Verilator, a C++17 compiler, Icarus and Python 3. The upstream RTL hashes are checked before use.

```bash
cargo build --locked --release --bin bio2rtl --example check-gpio-composition \
  --example prove-counter-projection --example check-retirement-control
export BIO2RTL=$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")
export BIO2RTL_PROOF_YOSYS=$(realpath "$(command -v yosys)")
: "${BIO_SIM:?pinned bio-sim checkout}" "${OBJ:?stock Verilator object directory}"
D=build/startup-qualification
mkdir -p "$D"
"$(dirname "$BIO2RTL")/examples/prove-counter-projection" "$BIO_SIM" "$D/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tools/bio_reference/composition/build_observer.sh "$BIO_SIM" "$OBJ" tests/timing/startup/trace.cpp "$D/observer"
bash tests/timing/startup/run.sh tests/timing/startup/listings/commission.dis 257 "$D/commission" "$D/projection" "$D/observer/observe"
bash tests/timing/startup/run.sh tests/timing/startup/listings/bias_tick.dis 512 "$D/bias_tick" "$D/projection" "$D/observer/observe"
python3 tests/timing/startup/mutations.py "$D/bias_tick/deployment" "$D/bias_tick/replay" "$D/faults" "$BIO2RTL_PROOF_YOSYS"
```

Use a fresh output folder for each listing and Q. For the 11 acceptance listings use Q=16384; for the previous four I/O timing listings use Q=512. The helper emits a project, the formal inputs and results, portable and mapped RTL, elapsed-clock trace, per-edge pin file and Icarus replay. The published traces keep only changes through the second transaction and per-snap observations. To exercise host order, run `tests/timing/startup/replay.py` with the same arguments as in `run.sh` and `--variant 1` (19 extra ACLK before the start write and changed startup input), `--variant 2` (I/O configuration after start), or `--variant 3` (restart the divider while stopped, then enable/restart core zero separately). The trace clock origin is the first rising ACLK in the stock simulator. GPIO samples use the pre-edge synchronizer and the recorded pad values use the post-edge outputs.

## Measured startup boundaries

All clocks below are rising edges counted from the first ACLK in the official simulator. The 25 MHz clock and integer divider are common to the BIO and the generated circuit. The verifier checks the 1,024 instruction words both after the host load and after the last transaction. During reset and load it monitors the official pin banks. From the start APB transaction onward it also replays every rising-edge input on the generated RTL and compares both 32-bit output banks, including DATA on released pins.

| Inputs | Q | Default-host finite comparison | Conditional reset/prefix and steady induction | Arbitrary host and four-core power-on |
|---|---:|---:|---:|---|
| 11 strict acceptance cases | 16,384 | 11/11, 557,088 compared ACLK per case | 11/11 | UNKNOWN |
| Previous four timing cases | 512 | 4/4, 138,272 ACLK per case | 4/4 | UNKNOWN |
| Three frozen startup cases, each run at both Q | 257, 512 | 6/6, respectively 8,770 and 17,440 ACLK per case | 6/6 | UNKNOWN |

On the default host, reset returned at 252, IMEM load at 33,020, divider configuration at 33,052, snapped I/O configuration at 33,148 and the start write at 33,180. R was 33,196. Core zero actually received reset on 16 consecutive clock edges from 33,184 through 33,199. PC zero reached its operand cutpoint at 33,204. The acceptance prefix parked at 33,234. Earlier initialized RTL exposed staged OE at 33,197 on every one of those eleven images. The official stage remained empty at the 33,198 startup snap. On the watchdog the instruction at PC 0x04 updated the write mask at 33,211 and PC 0x0c staged OE at 33,219. The port first enabled at 49,583; the second functional snap was 65,967. The compact traces preserve the snapped word, both synchronizer stages, write mask, live GPRs, write strobe and both pad banks. Tick records are **pre-edge**. Change records are **post-edge**.

The old witness started its independent recurrence at its selected observation boundary. With 1,024 preparation clocks, all eleven comparisons found a pin difference. With 17,408 clocks, eight passed. The three remaining programs had executed an idle-input transaction before that boundary. Their first post-snap live-state changes account for the three failures.

| Image | ACLK of first change | Retiring PC | Live change |
|---|---:|---:|---|
| interval_alarm | 49,617 | 0x3c | x8 increments from 0 to 1 |
| watchdog | 49,613 | 0x38 | x8 increments from 0 to 1 |
| window_trip | 49,608 | 0x50 | x8 takes the constant 1 |

For the new cases we varied the host order and the phase of the core reset independently of the divider. The extra start delay with changed initial inputs passed 6/6. Separating the divider restart from the core start moved the last effective CPU reset from R+3 to R+67 and PC-zero entry from R+8 to R+72. All six cases still reached the first functional snap. With I/O configuration deliberately delayed until after start, the first difference was at ACLK 33,128 on bias_tick and 33,132 on commission, at both Q values. The turn_port boot stage was zero and both traces agreed under this ordering. Across the 39 replay runs, 35 agreed and four exposed a host-order counterexample.

The [per-program results](results.json) include actual host timelines, clock bounds, SAT problem sizes and all L4 statuses. [Detailed change traces](traces), [three generated designs and deployment reports](generated), [old preparation-window results](original-warmups.json), [mutation results](negative-results.json) and the [historical six-image investigation](../../research-questions/io-timing/startup/README.md) accompany them. Each example project includes its own disassembly. Detailed replay evidence can be regenerated with the commands above.

The [regression record](regressions.json) contains the actual TR-1um cell and area deltas, ULX3S bitstream hashes, all three cycle-check sizes, fixed-cohort proof counts and counterexamples. The 15 prior initialized-only timing designs regenerated byte-for-byte. The eleven qualifying acceptance designs used the new reset contract in a separate deployment. The twelfth, mixer, retains its previous strict timing TIMEOUT. See the [fixed regression commands](../../acceptance-hc/reproduce.md) for the independent functional, FPGA and ASIC tests.
