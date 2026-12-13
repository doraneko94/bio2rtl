# Pico and Pico 2 measurement fixtures

The firmware directory contains separate `measure.uf2` and `measure.elf` files for each board and fixture. All twelve board/fixture pairs are **NOT_TESTED** on hardware. Pico SDK 2.2.0 linked both targets. The build selects 120 MHz clk_sys. The rates below describe the compiled settings.

1. Choose `pico` for the RP2040 Raspberry Pi Pico or `pico2` for the RP2350A Pico 2. Disconnect signals while loading a different fixture since the pin directions change. Use BOOTSEL while attaching USB to enter the ROM mass-storage loader. Copy the matching UF2 to the mounted BOOTSEL volume. This writes program flash. The board restarts after the transfer. On Linux, from the repository root, for example:

   ```sh
   uf2=build/spec-generality/firmware/pico-nine_workers/measure.uf2
   picotool info -a "$uf2"
   lsblk -o LABEL,MOUNTPOINTS
   # Set pico_mount to the actual mount point printed above.
   cp -- "$uf2" "${pico_mount:?set to the mounted BOOTSEL volume}/"
   ```

2. With USB unplugged, connect signal grounds. Pico header pin 3 is ground. Use only 3.3 V logic. Use separate USB power for Dabao and Pico. Connect only source outputs to Pico inputs or to high-impedance instrument channels. Tie inactive inputs to ground through 10 kΩ. The voltage reference and all outputs should stay separate from the other board's power rails.
3. With USB connector at the top and components facing you, pin 1 is top left. Use the board pin labels and pinout before applying power. The two boards share the header numbers below. [Pico pinout](https://datasheets.raspberrypi.com/pico/Pico-R3-A4-Pinout.pdf) · [Pico 2 pinout](https://pip-assets.raspberrypi.com/categories/1005-raspberry-pi-pico-2/documents/RP-008301-DS-1-Pico-2-Pinout.pdf)
4. To generate a slow input, use the Dabao firmware that provides `test clock start` and `test clock stop`. Dabao PB4 is physical pin 34. Connect that pin to one input below and probe it on the analyzer. Test each input individually, then drive multiple inputs with phase-controlled channels for simultaneous transitions. For quadrature use a generator with A/B patterns, for example 00→01→11→10→00, then reverse. The repository's [Dabao clock instructions](../../../README.md#demo-fpga) give the console procedure.

| Firmware | Inputs, Pico GPIO (physical pin) | Outputs, Pico GPIO (physical pin) | Expected observation |
|---|---|---|---|
| nine_workers | GP1,3,5,7,9,11,13,15 (2,5,7,10,12,15,17,20) | Per-input parity GP2,4,6,8,10,12,14,16 (4,6,9,11,14,16,19,21). Strobe GP0 (1). Periodic signal GP18 (24). | Toggle only the corresponding bit on a sampled falling edge, publish on the following strobe. Other inputs hold. At 3.75 Msamples/s GP18 is 1.875 MHz. From the second strobe, the periodic edge leads it by one PWM counter tick in the digital model. |
| window | GP1 (2) | Strobe GP0 (1), stored count LSB first GP2–5 (4,5,6,7) | Count rising edges in eight samples. Include an edge on expiry, save, then clear. Read the previous window until the next result is published. 3.75 Msamples/s. |
| trigger | GP1 (2) | Strobe GP0 (1), pulse GP2 (4) | One high sample for every fifth sampled falling edge, published one sample after the terminal event. Capture at sufficient rate for a 267 ns pulse. |
| meter | Level GP0 (1), byte select GP1–2 (2,4), active-high clear GP3 (5) | Result byte GP4–11 (6,7,9,10,11,12,14,15) | 256 µs bench interval. Read all four bytes LSB first while another High is accumulating. First Low stores the preceding count. Clear has priority. A paused High keeps counting to saturation. CPU service time and actual missed-wrap rate require measurement. |
| encoder_pwm | A GP0 (1), B GP1 (2) | PWM GP2 (4), low seven count bits GP3–9 (5,6,7,9,10,11,12) | A transition updates direction from A XOR B. B-only changes hold the count. The low four count bits control a 16-sample PWM. The 1 ksample/s bench setting gives a nominal 62.5 Hz PWM. |
| complementary | None | PWM0A GP0 (1), PWM1A GP2 (4) | One 16 µs period at the bench setting. Each pulse is 6 µs with a 2 µs both-low interval between pulses. Both start Low. Capture both pins to test overlap and relative phase. |

5. Reset via RUN (physical pin 30) to ground then release, or power cycle. Hold inputs Low during startup and record the first publications. Stop and resume the external input with the Pico timebase still running. Compare stable samples with the same input waveform on Baochip under its recorded Quantum and synchronization settings. Different absolute sample phases can produce different counts near an edge.
6. For a quantitative test record the UF2 SHA-256, board, logic levels, generator, timebase and analyzer sample rate. Measure at least 100 input periods and record input, strobe if exported, every relevant output and reset. Sweep High/Low width and edge phase across a sample transition. Compare counts, clipping, publication order, dead time and output enables; record the distribution of delays and missed samples. Pulses between sample instants can be missed; no global minimum pulse width or pad-delay bound is qualified. Scope the CPU-only fixtures against an external time reference, since they export no strobe. Existing evidence does not cover flash stalls, electrical recovery or startup glitches.

For the pulse meter, counts longer than practical bench runs, including 0xffffffff saturation, have a separate arbitrary-state C proof. A short physical trace cannot validate that boundary. For the static PWM method, two counters compare in hardware and begin on the same register write. Physical edge alignment is an instrument measurement. [Pico SDK PWM documentation](https://www.raspberrypi.com/documentation/pico-sdk/hardware.html#hardware_pwm)
