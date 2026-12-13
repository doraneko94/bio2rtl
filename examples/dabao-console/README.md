# Dabao console used for the two BIO programs

The [English](../../README.md#xous-console) and [Japanese](../../README_ja.md#xous-console) instructions build the Xous PR head and install the bio-loader PR head directly from the contributors’ forks. Both BIO programs use these same revisions.

| Tool | Submitted change | Tested commit |
|---|---|---|
| Xous | [PR #1038](https://github.com/betrusted-io/xous-core/pull/1038) | [13140b2150d0ebbfe246316aa3c80c115b2e9425](https://github.com/doraneko94/xous-core/commit/13140b2150d0ebbfe246316aa3c80c115b2e9425) |
| bio-loader | [PR #1](https://github.com/baochip/bio-loader/pull/1) | [65b53254c126c10c66263656139eb51b200167ed](https://github.com/doraneko94/bio-loader/commit/65b53254c126c10c66263656139eb51b200167ed) |

## What the console can drive

The loader sends a program, a BIO pad list and a Quantum frequency, then reloads the core. The standard console can read and write FIFO0 with `bio rx` and `bio tx`. Both demo programs read GPIO. Sending a FIFO word does not change those input pins. `test timer` logs elapsed seconds and supplies no pad waveform. The touch and WS2812 commands use their own device protocols. [Command registration](https://github.com/doraneko94/xous-core/blob/13140b2150d0ebbfe246316aa3c80c115b2e9425/apps-dabao/dabao-console/src/cmds.rs) · [BIO command](https://github.com/doraneko94/xous-core/blob/13140b2150d0ebbfe246316aa3c80c115b2e9425/apps-dabao/dabao-console/src/cmds/bio.rs) · [Standard tests](https://github.com/doraneko94/xous-core/blob/13140b2150d0ebbfe246316aa3c80c115b2e9425/apps-dabao/dabao-console/src/cmds/test.rs)

| Operation | Result with the submitted tools |
|---|---|
| Upload either unchanged program, configure its pads at 50 kHz, reload | Passed with the actual host CLI and device command on a pseudo-terminal. On-board transfer is **NOT_TESTED**. |
| Generate COUNT, CAPTURE and RESET on Dabao | No standard console operation supplies these three independent signals. The expected sequence and the BIO, FPGA and IC input pins are in the [counter guide](../counter_capture_8bit/README.md#pins). |
| Shift eight data bits, latch the setting, clear the PDM and supply continuous TICK | No standard console operation supplies this sequence. Quantum schedules the BIO input reads. PB12 needs a separate TICK source. [PDM input timing](../serial_pdm_8bit/README.md#pins) |
| Drive the same stimulus into several implementations | Electrically possible with one compatible source, a common ground and adequate settling time. No such source is supplied by this firmware. Physical fan-out, loading and LED observations are **NOT_TESTED**. |

The independent simulated stimuli remain available. For a physical comparison, an existing 3.3 V-compatible pattern generator could replay these sequences. A second BIO core on the same board would require a separate program, independent pad and core ownership, and timing verification. Neither option was implemented or attached for this evaluation. [Counter stimulus](../counter_capture_8bit/sequence.csv) · [PDM stimulus](../serial_pdm_8bit/vectors.json)

<a id="restore"></a>

## Transfer and recovery

- Use the pin list for the binary you are loading. The general-purpose loader accepts arbitrary images; it does not identify a demo from its contents.
- If the final acknowledgement is missing, repeat the whole upload, including the pad and clock settings. A standalone `ERR` on a packet requests a retry. An `ERR` followed by a reason terminates the upload and shows the device error.
- For a routing error, resolve the resource conflict and use `bio reload` to retry the saved configuration. If a program or validity write failed, send the complete image again. Images marked as being written are blocked on restart. Retrying an acknowledged terminal packet on the fixed console preserves the saved bytes.
- To restore previous firmware, remove the wiring with power off and use your saved matching set of three UF2 files. Restore your original BIO program and settings separately. [First-boot precautions](../../docs/SETUP_en.md#windows)

## Build verification

A fresh Windows checkout at the Xous SHA above was built with `cargo xtask dabao dabao-console`. The fork had no release tags. Without them the signer stopped at `SemVer::from_git: no major version`. Fetching the official tags furnished the version metadata for the same source commit. The build also reported its existing local `utralib/build.rs` difference against the crates.io release.

| Image | File bytes | 512-byte UF2 blocks | Programmed bytes |
|---|---:|---:|---:|
| loader.uf2 | 242,176 | 473 | 121,088 |
| xous.uf2 | 2,385,408 | 4,659 | 1,192,704 |
| apps.uf2 | 607,744 | 1,187 | 303,872 |

Every UF2 block passed the address, sequence, magic, family and size checks. The application occupies `0x602FFD00..0x6034A000` (end exclusive), leaving 589,824 bytes in its 893,696-byte partition. The app payload contains the BIO loader's messages and neither retired demo dispatcher string. The checksums identify this particular build. [SHA-256](SHA256SUMS) · [Partition definitions](https://github.com/doraneko94/xous-core/blob/13140b2150d0ebbfe246316aa3c80c115b2e9425/libs/bao1x-api/src/offsets/dabao.rs)

From the bio2rtl checkout in PowerShell, verify your images with the following command. Physical USB, power interruption, pin routing and waveforms on Dabao remain **NOT_TESTED**.

```powershell
py tests/practical/check_console_uf2.py ../xous-core/target/riscv32imac-unknown-xous-elf/release
```

[Protocol tests and compatibility matrix](../../docs/practical/upstream-tools.md)
