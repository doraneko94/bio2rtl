# Dabao console for the counter and serial PDM

[日本語の手順](../../README_ja.md#xous-console) · [English instructions](../../README.md#xous-console)

Copy [`apps-dabao`](replacement/apps-dabao/) from `replacement` into the root of the [official xous-core checkout](https://github.com/betrusted-io/xous-core). Merge the folders and overwrite the three matching files. Both demos use the same Xous build.

[`replacement`](replacement/) 内の `apps-dabao` を公式の `xous-core` 直下にコピーし、既存のフォルダに統合します。次の5ファイルのうち、先頭の3ファイルは上書き、残りの2ファイルは新規追加です。

| File under `apps-dabao/dabao-console/src/` | Purpose |
|---|---|
| [cmds.rs](replacement/apps-dabao/dabao-console/src/cmds.rs) | Retains host ownership across console commands |
| [cmds/bio.rs](replacement/apps-dabao/dabao-console/src/cmds/bio.rs) | Records the applied BIO configuration and guards configuration changes during a test |
| [cmds/test.rs](replacement/apps-dabao/dabao-console/src/cmds/test.rs) | Registers both demos alongside the standard commands |
| [cmds/counter.rs](replacement/apps-dabao/dabao-console/src/cmds/counter.rs) | Drives COUNT, CAPTURE and RESET |
| [cmds/serialpdm.rs](replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs) | Drives serial data, shift, latch, reset and TICK |

## Switch demos / 切り替え

Run `test` in the Dabao console to see both commands. The loaded program, BIO pins and requested 50 kHz Quantum must match the selected demo. End the counter with `test counter close`. For PDM, run `test serialpdm stop` and `test serialpdm close`.

Dabaoで `test` を実行すると両デモのコマンドが表示されます。カウンタは `test counter close`、PDMは `test serialpdm stop` と `test serialpdm close` で終了します。

After `Released` or `Host pads released`, disconnect USB and remove all jumpers and LEDs. PB11 changes direction between demos. Reconnect USB, then [load the next program](../../README.md#bio-upload).

`Released` または `Host pads released` が表示されたらUSBを抜き、ジャンパ線とLEDをすべて外します。PB11はデモによって入出力が逆になります。USBをつなぎ直し、[次のプログラムを転送](../../README_ja.md#bio-upload)します。

<a id="restore"></a>

## Troubleshooting and recovery / エラー時の対処と復元

| Symptom / 症状 | Action | 対処 |
|---|---|---|
| No COM port / ポートがない | Eject `BAOCHIP` and press PROG. Close other terminals. | `BAOCHIP` を安全に取り外し、PROGを押します。他のシリアル端末は閉じます。 |
| `Load the … BIO` | Upload the matching program with the listed pins and clock. | デモの転送コマンドで機械語、端子、周波数をまとめて設定します。 |
| `close first` / `Host pad release failed` | Reopen the console if necessary and retry `close` for the active demo. | 必要ならコンソールに再接続し、使用中のデモの `close` を再実行します。 |
| `ERR run test … close before changing the BIO` | Open the console, run the indicated `close` command, then retry the upload. | コンソールで指定された `close` を実行してから再転送します。 |
| `ERR cannot claim/release/map/unmap BIO pin…` | The core is stopped. Resolve the pin error, then enter `bio reload` to retry the saved configuration. Outstanding reservations are retained for cleanup. | コアは停止しています。原因を解消し、コンソールで `bio reload` を再実行します。残っている予約の解放から再開します。 |
| `ERR cannot write BIO … (key …)` / `ERR incomplete saved BIO program` | Run the same bio-loader upload again, including pins and clock. A partial image cannot start after reboot. | 同じ端子・周波数を指定して機械語を先頭から再転送します。保存途中のイメージは再起動時に実行されません。 |
| No response / 応答がない | Reset before repeating the test to avoid counting twice. | 二重計数を避けるため、リセットしてから試験をやり直します。 |
| `Host pads unavailable` | Check for other users of the pins. | SDやQSPIなどが同じ端子を使用していないか確認します。 |

To restore the original setup, remove the wiring with power off, [flash your saved UF2 files](../../README.md#xous-flash) and reload your original BIO program, pins and clock.

元の構成に戻すときは、電源を切って配線を外し、[保存しておいたUF2一式を書き戻します](../../README_ja.md#xous-flash)。元のBIOプログラムを以前の端子と周波数で転送します。

## Build verification

The [README build steps](../../README.md#xous-console) were run on Windows in a fresh clone of the official default branch, `dev`. The five copied Rust files matched the distributed replacement byte for byte. The table and [SHA-256 checksums](SHA256SUMS) identify the resulting firmware. [Verified Xous commit](https://github.com/betrusted-io/xous-core/commit/19bdc46729c7c8ebe8842d3573f9146632ad0a5a)

Windowsで公式Xousを新規cloneし、[READMEの手順](../../README_ja.md#xous-console)で配布ファイルを上書きしてビルドしました。表とハッシュはこのビルドで得た値です。

| Image | File bytes | Blocks | Programmed bytes |
|---|---:|---:|---:|
| loader.uf2 | 242,176 | 473 | 121,088 |
| xous.uf2 | 2,385,408 | 4,659 | 1,192,704 |
| apps.uf2 | 730,624 | 1,427 | 365,312 |

The signed application starts at `0x602FFD00` and its last UF2 block ends at `0x60359000` (exclusive). The partition ends at `0x603DA000`. **528,384 of 893,696 bytes remain free.** All blocks have the expected Baochip family, address, sequence, size and magic. Both demo help strings are present in the app payload. [Dabao partition definition](https://github.com/betrusted-io/xous-core/blob/19bdc46729c7c8ebe8842d3573f9146632ad0a5a/libs/bao1x-api/src/offsets/dabao.rs)

With the two checkouts side by side, the optional verification command from `bio2rtl` is `py tests/practical/check_console_uf2.py ../xous-core/target/riscv32imac-unknown-xous-elf/release`. USB upload, physical pad release, LED behavior and TICK frequency on the integrated firmware are **NOT_TESTED**.
