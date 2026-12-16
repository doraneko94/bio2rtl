# Replacing the BIO with the FPGA or dedicated ICs

We verified both demos on Dabao, the ULX3S and the discrete IC circuits. The [Dabao Hackathon video](https://www.youtube.com/watch?v=G8dgRv0rvxQ) shows the counter demo.

Use the three columns in order. Each stage uses the same Dabao console firmware, the same CPU signal generator and one set of active-high LEDs. Each LED has its own 2.2 kΩ series resistor to the LED anode. The cathode returns to common ground. Pin numbers for the DIP packages are top-view. ULX3S J1 numbers below identify **PCB pads**. The official schematic numbers the female right-angle header. The board notes specify swapping odd/even positions for a vertical male header. Identify the GN/GP net and pin 1 before wiring. Confirm bank 0 is supplied at 3.3 V for LVCMOS33. Both board revisions connect GN3 solely to U1.C10 and PCB pad J1-11. The LPF configures a 4 mA output with internal pulls disabled.

| Counter signal | Main CPU | Stage 1 · BIO | Stage 2 · ULX3S J1 (ball) | Stage 3 · DIP pin |
|---|---|---|---|---|
| COUNT | PB5 | PB1 | 6 (B11) | HC393 1 |
| CAPTURE | PC12 | PB2 | 8 (A10) | HC273 11 |
| RESET | PB11 | PB3 | 7 (A11) | HC393 2 and 12, HC04 1; HC04 2 → HC273 1 |
| D0 | | PC0 | 11 (C10) | HC273 2 |
| D1 | | PC1 | 12 (B9) | HC273 5 |
| D2 | | PC2 | 13 (A8) | HC273 6 |
| D3 | | PC3 | 14 (A7) | HC273 9 |
| D4 | | PC7 | 15 (B8) | HC273 12 |
| D5 | | PC8 | 16 (C8) | HC273 15 |
| D6 | | PC10 | 17 (C7) | HC273 16 |
| D7 | | PC11 | 18 (C6) | HC273 19 |

| Serial PDM signal | Main CPU | Stage 1 · BIO | Stage 2 · ULX3S J1 (ball) | Stage 3 · DIP pin |
|---|---|---|---|---|
| DATA | PB5 | PB1 | 6 (B11) | HC595 14 |
| SHIFT_CLK | PC12 | PB2 | 8 (A10) | HC595 11 |
| LATCH | PB4 | PB3 | 7 (A11) | HC595 12 |
| RESET_n | PC10 | PB11 | 10 (A9) | HC273 1 and HC175 1 |
| TICK | PC11 | PB12 | 9 (B10) | HC273 11 and HC175 9 |
| PDM_OUT | | PC0 | 11 (C10) | HC175 2 |

1. Upload the selected program at 50 kHz. After `Reload complete`, disconnect power and wire the stage 1 column. Reconnect power, open Tera Term, run `bio reload` and wait for `BIO load successful`. Run the signal sequence below, entering one command at a time.
2. For PDM finish at level 0 and allow at least one full TICK before closing. Run `test close`, wait for `Released`, then `bio clear` and wait for `CLEAR`. This stops the BIO and invalidates its saved program.
3. Power down and remove all CPU-to-BIO jumpers. Move the existing LED connections to the stage 2 column. Keep the separate boards' positive supplies isolated and establish a common ground. Program the ULX3S with the appropriate bitstream. After both boards are powered, connect the CPU signal outputs directly to the FPGA inputs. Run the same commands using the main CPU alone.
4. Close the test, disconnect signal leads before removing power and disconnect the FPGA. Build the numbered IC circuit and move the LEDs to stage 3. Power both systems before reconnecting the signal leads. Run the same commands. The BIO stays cleared throughout stages 2 and 3. Both stages use the firmware already on Dabao. Connect just one driver to each LED. [Counter DIP connections](../../examples/counter_capture_8bit/wiring.md) · [PDM DIP connections](../../examples/serial_pdm_8bit/wiring.md)

**Counter** · The held byte after each operation is 00, 00, 06, 06, 09, 00.

```text
test counter reset
test counter count 6
test counter capture
test counter count 3
test counter capture
test counter reset
test close
```

**Serial PDM** · With the level held, 0, 64, 128, 192 and 255 give that many high intervals per 256 ticks. The CPU sends the setting MSB first, latches it and runs TICK independently. Pause for a few seconds at each level to see how the LED changes.

```text
test serialpdm level 0
test serialpdm level 64
test serialpdm level 128
test serialpdm level 192
test serialpdm level 255
test serialpdm level 0
```

After the last `level 0`, wait at least one full TICK for the LED to turn off. Then release the pins.

```text
test close
```

The FPGA samples asynchronously presented CPU signals through two registers at 25 MHz. It accepts a synchronized sample every 500 clocks and publishes the preceding update. Hold each input level across a sample. Allow two sample periods plus synchronizer latency before observing the result. The ICs respond directly to edges. Observe setup/hold, ripple settling and reset recovery and separate dependent edges. The shared 50 kHz nominal rate describes sample-level operation. [Board v3.0.8 schematic](https://github.com/emard/ulx3s/blob/9908a1f80f4e0daf7cadac7b73228ce745a13d85/gpio.sch) · [Board v3.1.8 schematic](https://github.com/emard/ulx3s/blob/5cfa41fa7fa51ea2de396dafb3b81ff3fe69b0d5/gpio.sch)

## Reproducing the digital checks

Use the listing produced by bio-sim in every command below. From the checkout root choose `TOP=counter` and `D=examples/counter_capture_8bit`, or `TOP=serial_pdm` and `D=examples/serial_pdm_8bit`. Set `LISTING` to the absolute path of the new listing. Run the tools in a fresh output directory.

```bash
OUT=$(mktemp -d)
bio2rtl spec "$LISTING" -o "$OUT/spec"
bio2rtl build "$LISTING" -c "$D/project.toml" --build-dir "$OUT/tr1um"
bio2rtl deploy "$LISTING" -c "$D/project.toml" -o "$OUT/fpga"
(cd "$OUT/fpga" && yosys -p "read_verilog -sv core.sv; synth_ecp5 -top $TOP -json synth.json; write_verilog -noattr gates.v")
nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 --json "$OUT/fpga/synth.json" \
  --lpf "$D/fpga/pins.lpf" --write "$OUT/routed.json" --textcfg "$OUT/design.config" --report "$OUT/route.json"
ecppack --compress "$OUT/design.config" "$OUT/$TOP.bit"
python3 tests/practical/clocked_fpga.py "$OUT/fpga" "$OUT/rtl-test"
python3 tests/practical/clocked_fpga.py "$OUT/fpga" "$OUT/gate-test" --cells "$ECP5_CELLS"
python3 examples/counter_capture_8bit/fpga/check_pins.py "$OUT/routed.json" "$TRELLIS_IO_DB" --demo "$TOP"
```

Set `ECP5_CELLS` to Yosys' `ecp5/cells_sim.v` and `TRELLIS_IO_DB` to Trellis' `ECP5/LFE5U-85F/iodb.json`. The gate test samples every reference clock. The IC models and the official APB simulation also check the steady observations under their respective timing contracts. The JSON records the C and assembly image hashes separately. [Resource counts, proof levels and bitstream hashes](fpga-ports.json)
