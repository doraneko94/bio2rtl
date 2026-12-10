# Pico / Pico 2 test fixture

All physical tests below are **NOT_TESTED**. Use the ELF / UF2 for the board in its folder. The CPU-free parallel capture and the three mixed designs have different pin maps. The sample clock uses the 12 MHz board crystal and a 120 MHz system PLL.

From the repository root, after regenerating the development reports, build the firmware using the Pico SDK 2.2.0, Arm GNU toolchain and picotool. In the development checkout the tool environment is set by `. build/spec-platform/arm-env.sh`. A new installation can set `PICO_SDK_PATH` to its own SDK checkout and put the Arm tools, pioasm and picotool on PATH.

```bash
out="$PWD/build/spec-circuits"
for board in pico pico2; do
    for spec in capture countdown interlock serial; do
        method='Sampled circuit partition'
        case "$spec" in
            capture) id=2; method='PWM strobe and parallel capture register'; mode='' ;;
            countdown) id=6; mode='PIO counter' ;;
            interlock) id=7; mode='INTERP + PIO counter' ;;
            serial) id=8; mode='INTERP + PIO' ;;
        esac
        BENCH_METHOD="$method" BENCH_PARTITION="$mode" bash tests/spec/pico/build.sh \
            "$out/development/$id/analysis" "$board" "$out/firmware/$board-$spec"
        BENCH_METHOD='CPU sampled transfer with PWM wrap polling' bash tests/spec/pico/build.sh \
            "$out/development/$id/analysis" "$board" "$out/firmware/$board-$spec-cpu"
    done
done
python3 tests/spec/circuits/linked.py "$out/firmware"
sha256sum "$out"/firmware/*/measure.uf2
```

If CMake needs a picotool package path, append `-Dpicotool_DIR=/path/to/lib/cmake/picotool` to the build invocation. In this checkout it is `$PWD/build/spec-generality/official-tools/lib/cmake/picotool`. Hold BOOTSEL while connecting USB. Copy one matching `measure.uf2` to the mounted volume (normally RPI-RP2 or RP2350). For example, set the path to that volume and run:

```bash
cp build/spec-circuits/firmware/pico-capture/measure.uf2 "$PICO_BOOT_VOLUME/"
```

Disconnect drive sources while changing tests. Connect generator/Dabao GND, Pico GND (for example header pin 3), and analyzer GND. All signal pins here are 3.3 V GPIO. Use a 3.3 V push-pull generator for active inputs or switches to GND/3V3 with a defined idle level. Observe Pico outputs with high-impedance inputs. A previously tested Dabao slow-clock output can drive a single trigger/clock input with the remaining stimulus inputs held static. For the bus patterns use a digital pattern generator or a multichannel GPIO source. Compare the same stimulus sequence with the BIO or the supplied C reference, using sample boundaries for alignment.

| Firmware | Drive Pico inputs (GP numbers) | Observe on Pico | Expected operation |
|---|---|---|---|
| capture | GP1 trigger, GP2–GP9 payload low bit first | GP0 sample strobe; GP10–17 stored byte low bit first | With payload 0xA5, make a stable low-high transition on GP1. Capture on the sampled rising edge. The previous sample is published, so the new byte appears at the following sample. Changes without a new edge hold the byte. |
| countdown | GP0 trigger; GP1–5 width low bit first | GP6 active pulse | With width 5 a rising sampled edge loads 5. Subsequent untriggered updates count 4,3,2,1,0. A fresh rising edge reloads even during the pulse. Width zero gives low. |
| interlock | GP0 permit, GP1 inhibit; GP2–6 duty low bit first | GP7 waveform | With permit high, inhibit low and duty 8, expect 8 active sample slots per 32. Inhibit suppresses the sampled output. The internal phase continues to advance. |
| serial | GP0 serial clock, GP1 data | GP2–5 result low bit first | Apply 1,0,1,1 on four successive rising sampled clocks. Previous result holds for the first three; the fourth completes binary 1011, published at the following sample. |

GP0–GP1 are header 1–2, GP2–GP5 are 4–7, GP6–GP9 are 9–12, GP10–GP13 are 14–17, and GP14–GP17 are 19–22 on Pico and Pico 2. Read the printed GP markings. During the capture test GP0 is driven by PWM. During the other tests the CPU polls PWM wrap internally and GP0 accepts the external stimulus.

The sample period in the capture bench image is 32/120 MHz, about 266.7 ns. The mixed firmware uses a **bench-only** 1 ksample/s setting for these source listings without a host period. For the initial logical tests keep each input level for at least four sample periods and keep parallel data stable around the trigger. Record a simultaneous trace of trigger, payload and output for multiple cycles. Then sweep high and low widths and input phase across one sample interval. Record apertures that captured and missed events. A pulse entirely between samples can be missed by design. Measure external propagation separately. Power-cycle or use RUN reset and verify the initial low/zero output before the first trigger. Store board identity, UF2 hash, supply, stimulus file, sample/logic traces and instrument settings with the measurements. The mixed service loop has no guaranteed worst-case bound; a successful 1 ksample/s bench run would establish operation under those test conditions.

The four `-cpu` images run the full update on core 0 and poll the PWM wrap at the bench-only 1 ksample/s setting. For the CPU capture comparison, drive GP0 (trigger) and GP1–GP8 (payload), and observe GP9–GP16 (stored byte). This fixture uses GP0 as an input. Rewire with both boards unpowered when switching to the autonomous capture fixture. The countdown, interlock and serial comparisons use the same pins as their mixed versions. `linked.json` records both binary hashes, any separately linked `bio_step`, and the startup/service routine for each image.
