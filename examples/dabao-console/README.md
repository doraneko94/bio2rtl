# Dabao console for the counter and serial PDM

Both demos run from one `apps.uf2`. The main CPU generates the test signals. Use bio-loader to load the BIO program for the selected demo. The root guides include the upload command, pad list, jumper wiring and LED checks for each demo. [English](../../README.md#dabao) · [日本語](../../README_ja.md#dabao)

## Install the common console / 共通コンソールの導入

From the bio2rtl root in Windows PowerShell, follow steps 1.1–1.4 in the root guide to create a fresh checkout of Xous `3fb952f0f81d83ed8dd44f57a6a68ec42f298578`, install the sources and run `cargo xtask dabao dabao-console`. For the first installation, flash all three UF2s from the same build onto a development Dabao. Keep your previous firmware and BIO configuration for recovery. [English instructions and first-boot precautions](../../README.md#xous-console) · [日本語の手順と初回書き込み時の注意](../../README_ja.md#xous-console)

| File under `apps-dabao/dabao-console/src/` | Purpose |
|---|---|
| [cmds.rs](replacement/apps-dabao/dabao-console/src/cmds.rs) | Retains host ownership across console commands |
| [cmds/bio.rs](replacement/apps-dabao/dabao-console/src/cmds/bio.rs) | Records the applied BIO configuration and guards configuration changes during a test |
| [cmds/test.rs](replacement/apps-dabao/dabao-console/src/cmds/test.rs) | Registers both demos alongside the standard commands |
| [cmds/counter.rs](replacement/apps-dabao/dabao-console/src/cmds/counter.rs) | Drives COUNT, CAPTURE and RESET |
| [cmds/serialpdm.rs](replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs) | Drives serial data, shift, latch, reset and TICK |

## Switch demos / 切り替え

1. With jumpers and LEDs disconnected, upload the appropriate `program.bin` with the demo's documented pads and `--quantum 50KHz`. Disconnect power before wiring the demo. Reconnect and open `bio-loader --port $Port --console`. Enter `test` to see both commands.
2. Run `test counter init` or `test serialpdm init`. The loader checks the CRC-32 of the padded program it applied, the actual mapped BIO pad mask and the requested Quantum frequency. An unrecognized image, mismatched routing or clock setting leaves stimulus initialization disabled. This catches accidental configuration changes. Physical wiring and the board clock still require inspection or measurement.
3. To switch, use `test counter close` or, for PDM, `test serialpdm stop` followed by `test serialpdm close`. Wait for `Released` or `Host pads released`. On release failure, retry the same demo's `close`. Until cleanup succeeds, the owner keeps its grant and the console rejects another demo and BIO reconfiguration. A closed PC terminal can be reconnected to send `close`.
4. Exit the terminal with Ctrl+C, power down and disconnect jumpers and LEDs. Repeat step 1 for the next BIO. Pin 27 changes direction, and pins 4 and 5 drive PDM stimuli after serving as counter outputs.

カウンタは `test counter close`、PDMは `test serialpdm stop` と `test serialpdm close` で終了します。解放エラー時は同じ `close` を再実行します。解放後に電源を切って配線を外し、次のBIOを指定の端子と50 kHzで転送します。再配線は電源を切って行ってください。変更したBIOや端子割り当てではデモ用の `init` は拒否されます。

## Restore / 復元

Power down and disconnect the test wiring. Restore the saved firmware and BIO using the [recovery instructions](../../README.md#recovery). To restore the three original source files and remove the two added drivers in your disposable Xous checkout, run this in the PowerShell session used for the build.

復元時は電源を切って信号線を外し、[保存したUF2一式とBIOを復元](../../README_ja.md#recovery)します。作業コピーのソースを元に戻すには、ビルド時のPowerShellで以下を実行します。

```powershell
git -C $Work restore -- "$Rel/cmds.rs" "$Rel/cmds/bio.rs" "$Rel/cmds/test.rs"
if ($LASTEXITCODE) { throw 'source restore failed' }
Remove-Item "$Work/$Rel/cmds/counter.rs","$Work/$Rel/cmds/serialpdm.rs"
git -C $Work status --short
```

## Build verification

These values come from a clean Windows build of the pinned Xous checkout. UF2 container sizes include block headers and padding. The programmed column counts the actual addressed 256-byte payloads.

| Image | File bytes | Blocks | Programmed bytes |
|---|---:|---:|---:|
| loader.uf2 | 252,928 | 494 | 126,464 |
| xous.uf2 | 2,352,640 | 4,595 | 1,176,320 |
| apps.uf2 | 714,240 | 1,395 | 357,120 |

The signed application starts at `0x602FFD00` and its last UF2 block ends at `0x60357000` (exclusive). The partition ends at `0x603DA000`. **536,576 of 893,696 bytes remain free.** All blocks have the expected Baochip family, address, sequence, size and magic. Both demo help strings are present in the app payload. [Dabao partition definition](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/libs/bao1x-api/src/offsets/dabao.rs) · [Build hashes](SHA256SUMS)

To check your generated files from the bio2rtl root in the same PowerShell session, run `py tests/practical/check_console_uf2.py "$Release"`. Record the hashes of the images you actually flash. USB upload, physical pad release, LED behavior and TICK frequency on the integrated firmware are **NOT_TESTED**.
