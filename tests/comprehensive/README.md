# Comprehensive machine-image fixtures

All pins are sampled once following a write to x20. Rising edges compare the present sample with the previous sample, including samples during reset. Unspecified pins have no functional role. Output bits are contiguous and little-endian starting at GPIO16, except for the variable shifter at GPIO24. The independent Python oracle emits resolved input, DATA and OE for each sample. All directed sequences are followed by 257 samples from the specified PRNG seed. The manifest freezes the little-endian packed trace of three 32-bit words per sample. It also identifies the separately linked long filter. The oracle and expected traces are used only for comparison.

| Image | Inputs, low bit first | Update and publication |
|---|---|---|
| programmable_reload_timer | preset[7:0], tick, reset | Clear dominates. On rise increment, or reload at 255. Publish count and terminal. |
| serial_limit_alarm | data, shift, latch, sample, reset, measurement[7:0] | Sample compares unsigned measurement with old committed threshold. Latch uses old receive byte. Reset clears only alarm. |
| signed_hysteresis | value[7:0], sample, reset | On rising sample signed value ≥24 sets, ≤−32 clears, otherwise holds. High reset dominates. |
| majority_history_5 | data, sample, reset | Five most recent bits including new data. Publish sum ≥3. Reset zero fills. |
| dual_pulse_timestamp | A, B, select B, reset | Each Quantum save pre-increment time on rises, subtract on paired falls modulo 4096. Publish selected width plus persistent valid. Reset invalidates both. An interval ≥4096 samples aliases a shorter one. |
| serial_crc16 | data, shift, frame_start, capture | Level frame_start seeds FFFF, otherwise rising shift clocks MSB-first CCITT-FALSE; rising capture publishes updated CRC. |
| wide_signed_accumulator | value[7:0], load, tick, page[2:0], reset | Rising tick appends one byte or adds its signed value modulo 2⁶⁴. Publish selected byte plus sign. |
| variable_shift_engine | data[7:0], shift[7:0], mode[1:0], page[1:0], tick, reset | Rising tick appends, shifts logically right, shifts arithmetically right or rotates left. RV32 shift distance is modulo 32. |
| open_drain_handshake | request, data, ack, reset, bidirectional bus | One transaction per request. Capture DATA at acceptance, drive low for 1; sample resolved bus next Quantum, wait for ACK, release, then wait for low request. GPIO16 holds sampled status. RESET aborts. |
| dual_lane_nonlinear_filter | A[3:0], B[3:0], mode, reset | Per Quantum clamp each signed nibble to [−3,5]. Add or subtract it from that lane's state. Repeat `v = (5 * (v XOR (signed32(v) >> 3)) + K) mod 2^32` three times (91 for long), K=11 or 17. Publish bits 16:9 of each result. RESET zeros both. |

Build with the pinned bio-sim checkout from the root README and the GNU RV32 assembler toolchain. From the repository root run `python3 tests/comprehensive/freeze.py "$BIO_SIM" build/qa-freeze`. Compare its manifest and machine images with the files here. No SDK or external tool is added to normal spec runs.

The separate holdout.json fixes the first evaluation after commit 044dac0. The alarm, accumulator and handshake variants have the same external oracles but use different machine updates (precomputed comparison, subtraction with explicit borrow and one-hot phases). The 12-bit reload timer uses preset on pads 0–11, tick 12 and reset 13; terminal is output bit 12. The seven-sample history uses threshold four and a rolling population count. Reassemble with holdout.py using the same arguments as freeze.py.

## Reproduce the measurements

Run from the repository root. Use an empty output directory. The stock simulator and RV32 toolchain are required for qualification. The selection command by itself runs offline. Use the [repository installation instructions](../../README.md) for the FPGA tools and TR-1um PDK and the [startup instructions](../../docs/io-timing/startup/README.md) for the official Verilator objects and Yosys. Set `BIO_SIM` to the pinned bio-sim checkout, `OBJ` to its compiled Verilator object directory, and `PDK_ROOT` to the parent of TR-1um. Use the same Yosys distribution that produced the ECP5 JSON when simulating its vendor cells.

```bash
W=$(realpath -m build/new-comprehensive)
T=tests/comprehensive
mkdir -p "$W"
cargo build --locked --release --bins --example prove-counter-projection --example check-retirement-control --example check-gpio-composition
BIN="$(cargo metadata --format-version=1 --no-deps | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"]+"/release")')"
CLI="$BIN/bio2rtl"
SIM="$BIO_SIM/build/bio_sim"
export BIO2RTL_PROOF_YOSYS=$(realpath "$(command -v yosys)")
python3 "$T/freeze.py" "$BIO_SIM" "$W/assembly"
python3 "$T/holdout.py" "$BIO_SIM" "$W/holdout-assembly"
cmp "$W/assembly/manifest.json" "$T/manifest.json"
cmp "$W/holdout-assembly/manifest.json" "$T/holdout.json"
"$CLI" spec "$T/listings/serial_limit_alarm.dis" -o "$W/inspect"
```

The original 10 specifications include the separate long binary. The five later names must be passed explicitly to the first-stage driver. To repeat a historical first evaluation, run `assess.py` against an executable built from `40ec0ab` or `044dac0` respectively, into a different directory. The original oracle freezes and raw results are retained in Git. The final runs use the same binaries and input streams. Check the per-stage JSON for status, elapsed seconds and peak resident KiB. An incomplete SAT proof and lack of a matching board pinout do not establish an incorrect Boolean result.

```bash
holdouts=(reload_timer_12bit serial_limit_alarm_alt majority_history_7 wide_accumulator_alt open_drain_handshake_alt)
python3 "$T/assess.py" "$CLI" "$SIM" "$W/final"
python3 "$T/assess.py" "$CLI" "$SIM" "$W/holdout" "${holdouts[@]}"
python3 "$T/recheck.py" "$CLI" "$W" "$W/ship"
python3 "$T/replay.py" "$W" "$W/replay" "$SIM"
python3 "$T/replay.py" "$W" "$W/shipping-pins" "$SIM" --mapped-only --final-build
python3 "$T/alarm_sweep.py" "$SIM" "$W/alarm-sweep"
python3 "$T/alarm_sweep.py" "$SIM" "$W/alarm-supplement" --tails-only
python3 "$T/shared.py" "$CLI" "$W" "$W/shared"
python3 "$T/replay.py" "$W" "$W/shared-pins" "$SIM" dual_lane_nonlinear_filter dual_lane_nonlinear_filter_long --shared-board
python3 "$T/resource_faults.py" "$CLI" "$W" "$W/resources"
python3 "$T/mutations.py" "$CLI" "$BIO_SIM" "$W/mutants"
python3 "$T/invalid.py" "$CLI" "$BIO_SIM" "$W/final" "$W/invalid"
```

Use native formal Yosys for the proofs. Each timing project specifies its own divider, clock and startup contract. The cold proof and the finite cold witness have independent pass criteria. Both strict configurations are attempted without substituting a sample-equivalent design. For the initialized test, `warm.py` explicitly changes the host startup contract.

```bash
"$BIN/examples/prove-counter-projection" "$BIO_SIM" "$W/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
bash tools/bio_reference/composition/build_observer.sh "$BIO_SIM" "$OBJ" tests/timing/startup/trace.cpp "$W/observer"
python3 "$T/qualify.py" "$CLI" "$BIO_SIM" "$W/projection" "$W/final" "$W/final-proofs"
python3 "$T/qualify.py" "$CLI" "$BIO_SIM" "$W/projection" "$W/holdout" "$W/final-proofs"
python3 "$T/warm.py" "$CLI" "$W/final-proofs" "$W/warm"
python3 "$T/cold.py" "$CLI" "$W/final-proofs" "$W/cold-standalone"
python3 "$T/pin_trace.py" "$W/final-proofs" "$W/observer/observe" "$W/cold-pins"
python3 "$T/aperture.py" "$W/final-proofs" "$W/observer/observe" "$W/aperture"
python3 "$T/time_edges.py" "$W/final-proofs" "$W/observer/observe" "$W/edge-time"
python3 "$T/schematics.py" "$BIN/bio2rtl-rs" "$W" "$W/schematics-shipping"
python3 "$T/artifacts.py" "$W" "$W/artifacts"
```

Open `spec/report.html` from a design ZIP locally. For the ASIC drawing, extract the ZIP, run `bash examples/prepare_demo_xschem.sh /absolute/path/to/asic/xschem` at the repository root, then change to the extracted `asic/xschem` and run `xschem --rcfile xschemrc.bio2rtl NAME_core.sch` (replace `NAME` with the image name). The packaged SPICE is the independently generated structural reference. Export from Xschem and compare with `tests/practical/xschem.py`. When using compressed archives, make the FPGA scripts executable or invoke them with `bash`.

To check the updated host code and the 50 kHz PDM stop behavior independently:

```bash
rustc --edition 2021 --test tests/practical/stimulus.rs -o "$W/host"
"$W/host" --test-threads=1
python3 "$T/stop_vectors.py" "$W/stop.json"
python3 examples/simulate_demo.py examples/serial_pdm_8bit/program.bin "$W/stop.json" "$SIM" "$W/stopped" --divider 14000 --quantum-hz 50000 --hold-quanta 25
cargo test --locked --all-features --all-targets
make release-regression
```

Both firmware rebuilds use the replacement sources and pinned Xous build commands in the [counter guide](../../examples/counter_capture_8bit/dabao-console/README.md) and the [PDM guide](../../examples/serial_pdm_8bit/dabao-console/README.md). Historical and final measurements, the 25 MHz board archives, and known counterexamples are in the [qualification report](../../docs/comprehensive/README.md).
