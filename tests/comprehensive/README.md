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
