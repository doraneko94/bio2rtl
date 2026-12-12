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

Use this with `[clock].mode="timing-equivalent"`. Let R denote the last ACLK rising edge with the official divider reset asserted. The generated circuit must also be held in reset through R and released before R+1. The configured integer Q must be stable. Core zero owns the selected snapped banks. No other core, override or host writer may change the pads. Physical clock distribution, power-on pin bias, synchronizer metastability and board timing have not been measured.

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

Work in the repository root. Use the pinned bio-sim checkout and the same Rust/EDA tools as the [initialized timing qualification](../README.md). The simulator build directory must contain the stock Verilated APB objects. Development tools include RV32 GNU binutils, Yosys, Verilator, a C++17 compiler, Icarus and Python 3. The upstream RTL hashes are checked before use.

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
python3 tests/timing/startup/mutations.py "$D/commission/deployment" "$D/commission/replay" "$D/faults" "$BIO2RTL_PROOF_YOSYS"
```

Use a fresh output folder for each listing and Q. For the 11 acceptance listings use Q=16384; for the previous four I/O timing listings use Q=512. The helper emits a project, the formal inputs and results, portable and mapped RTL, elapsed-clock trace, per-edge pin file and Icarus replay. The published traces keep only changes through the second transaction and per-snap observations. To exercise host order, run `tests/timing/startup/replay.py` with the same arguments as in `run.sh` and `--variant 1` (19 extra ACLK before the start write and changed startup input) or `--variant 2` (I/O configuration after start). The trace clock origin is the first rising ACLK in the stock simulator. GPIO samples use the pre-edge synchronizer and the recorded pad values use the post-edge outputs.
