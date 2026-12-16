# Dabao test signals for the counter and serial PDM

Build one firmware for both demos. Follow the [English instructions](../../README.md#xous-console) or [日本語手順](../../README_ja.md#xous-console) to copy the [apps-dabao folder](replacement/apps-dabao/) with File Explorer, build Xous and load the three UF2 files. The host CPU drives the BIO, FPGA and IC inputs through the jumpers shown in the [counter](../counter_capture_8bit/README_en.md#pins) and [PDM](../serial_pdm_8bit/README_en.md#pins) tables.

| Command | Host output | Signal |
|---|---|---|
| `test counter count [N]` | PB5 | Send N falling-edge pulses, or one if N is omitted. |
| `test counter capture` | PC12 | Pulse CAPTURE high to publish the current count. |
| `test counter reset` | PB11 | Pulse RESET high to clear the count and capture register. |
| `test serialpdm level N` | PB5, PC12, PB4, PC10, PC11 | Shift N (0–255) MSB first and latch it. The first level starts TICK automatically. |
| `test serialpdm reset` | PC10 | Pulse RESET_n low. A running TICK resumes at the latched level. |

Type `test` for help. The first valid signal command claims the demo's pins. Counter pulses have 10 ms active and idle periods. PDM commands run between TICK pulses, with a target half-period of 500 µs. Actual frequency and jitter need a scope measurement.

Use `test close` when finished or before switching demos. It finishes the current TICK, stops the worker, returns the pins to input and releases the reservation. To finish with the PDM LED off, send `test serialpdm level 0` and allow at least one tick before closing.

<a id="restore"></a>

## Transfer and recovery

**Switching from the BIO to the FPGA and then to the ICs.** Finish PDM at level 0 and wait at least one full TICK. For either demo, run `test close` and wait for `Released`, then run `bio clear` and wait for `CLEAR`. This stops the BIO and disables automatic startup.

Power down, remove the CPU-to-BIO jumpers and move the same LEDs and resistors to the FPGA. Use the [wiring table](../../docs/practical/replacement-demo.md) for both stages. Connect the CPU signal leads after both boards have power. Start with `test counter reset` or `test serialpdm level 0`. Close the test and remove the signal leads before powering down. Move the LEDs to the ICs and repeat the test. Keep the BIO stopped throughout. The same firmware drives all three stages.

### Uploading or recovering a BIO program

1. Use bio-loader in PowerShell for uploads and Tera Term for interactive commands. Disconnect Tera Term before uploading. For the initial BIO test, upload the program with the documented pads and 50 kHz Quantum. Wait for **Reload complete** and let bio-loader exit. After reconnecting power, select Dabao's serial port in Tera Term. With the test pins released, enter `bio reload` and wait for `BIO load successful`.
2. A saved image can differ from the running core after a failed reload. The standard BIO command operates independently of the test commands. Close the active demo before changing the image, pins or clock, reloading the core, or clearing its settings. Closing the PC terminal alone leaves the console process running. If disconnected, reconnect to the same console and close the active demo.
3. If host pad release fails, the console keeps its grant. Retry `test close` and wait for the release acknowledgement before rewiring or switching. With power off, remove the old jumpers and LEDs before loading the other program.
4. If transfer completion is uncertain or a storage write failed, send the whole image again. For a BIO routing error, resolve the conflict and retry `bio reload` with the test pins released. [Protocol and recovery tests](../../docs/practical/upstream-tools.md)
5. To remove the demo commands, use a clean checkout at the pinned Xous SHA and build without the folder copy, or restore a matching, previously saved set of three UF2 files. Restore the BIO program and settings separately. [First-boot precautions](../../docs/SETUP_en.md#windows)

### Only the first character appears

The interactive console in the pinned bio-loader can return to its prompt after 200 ms without new bytes. A lone `b` after `bio reload` does not establish whether the command ran. Exit the loader console with Ctrl+C, then open the same COM port in Tera Term. With the test pins released, type `bio reload` and wait for `BIO load successful` before comparing outputs. Do not repeat a count command solely because its reply was missing.

## Build verification

| Component | Source used for both demos |
|---|---|
| Xous | [13140b2150d0ebbfe246316aa3c80c115b2e9425](https://github.com/doraneko94/xous-core/commit/13140b2150d0ebbfe246316aa3c80c115b2e9425), the head of [PR #1038](https://github.com/betrusted-io/xous-core/pull/1038). The demo copy replaces [test.rs](replacement/apps-dabao/dabao-console/src/cmds/test.rs) and adds [counter.rs](replacement/apps-dabao/dabao-console/src/cmds/counter.rs) and [serialpdm.rs](replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs). |
| Host CLI | [65b53254c126c10c66263656139eb51b200167ed](https://github.com/doraneko94/bio-loader/commit/65b53254c126c10c66263656139eb51b200167ed), the head of [PR #1](https://github.com/baochip/bio-loader/pull/1). |

A fresh Windows clone matched the Xous PR head before the copy. The Windows Shell folder merge produced exactly the three source changes above. The working copy of [bio.rs](https://github.com/doraneko94/xous-core/blob/13140b2150d0ebbfe246316aa3c80c115b2e9425/apps-dabao/dabao-console/src/cmds/bio.rs) matched the PR blob byte for byte. With no target directory, `cargo xtask dabao dabao-console` exited successfully. The build used the official Git tags for signing and reported the existing difference between the pinned checkout and the published `utralib/build.rs`.

| Image | Demo file bytes | Demo UF2 blocks | Demo programmed bytes | Generic programmed bytes |
|---|---:|---:|---:|---:|
| loader.uf2 | 242,176 | 473 | 121,088 | 121,088 |
| xous.uf2 | 2,385,408 | 4,659 | 1,192,704 | 1,192,704 |
| apps.uf2 | 706,048 | 1,379 | 353,024 | 303,872 |

**[Demo SHA-256](SHA256SUMS.demo) · [Generic SHA-256](SHA256SUMS)**. Every block passed the address, sequence, magic, family and size checks. The application partition has 893,696 bytes. The demo leaves 540,672 bytes free and the generic firmware leaves 589,824 bytes free. Select the matching variant when checking a build. Reversing the two variants failed for both sets of images.

```powershell
py tests/practical/check_console_uf2.py --variant demo ../xous-core/target/riscv32imac-unknown-xous-elf/release
```

For a build without the folder copy use `--variant generic`. The [host tests](../../tests/practical/console_demo.rs) execute the distributed files, dispatch a fresh command for each line and record the GPIO operations. They generate signals without a BIO image and cover invalid arguments, the counter display sequence, the serial bit order and latching, TICK, switching, failed release and worker failure.

Both demos used the same console firmware on Dabao. With the BIO stopped, the main CPU drove the test inputs for the ULX3S and the discrete IC circuits.
