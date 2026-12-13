# 直列入力PDM用のdabao-console

[日本語の実行手順](../../../README_ja.md#dabao) · [English instructions](../../../README.md#dabao)

このディレクトリには、DabaoのメインCPUから直列入力PDMの試験信号を出すためのRustソースが入っています。

| コピー元 | `xous-core/apps-dabao/dabao-console/src/cmds/` で行うこと |
|---|---|
| [test.rs](replacement/apps-dabao/dabao-console/src/cmds/test.rs) | 標準の `test.rs` を置き換え、`test serialpdm` を追加する |
| [serialpdm.rs](replacement/apps-dabao/dabao-console/src/cmds/serialpdm.rs) | `serialpdm.rs` を追加し、DATA、SHIFT_CLK、LATCH、RESET_n、TICKを制御する |

## Windowsでの実行順

1. [手順1.1](../../../README_ja.md#xous-console)で直列入力PDMを選びます。`$Demo` は `serial_pdm_8bit`、`$Module` は `serialpdm.rs` です。共通のコピー手順で上の2ファイルを取り込みます。
2. [手順1.2](../../../README_ja.md#xous-build)で `cargo xtask dabao dabao-console` を実行します。[手順1.3の注意事項](../../../README_ja.md#xous-flash)を確認し、初回は `loader.uf2`、`xous.uf2`、`apps.uf2` の3つをDabaoの `BAOCHIP` ドライブにコピーします。
3. 通常起動後、[USBシリアルのコンソール](../../../README_ja.md#bio-loader)で `test` を実行し、`test serialpdm` が表示されることを確認します。Ctrl+CでPowerShellに戻ります。
4. [直列入力PDMの転送・配線・操作](../../../README_ja.md#demo-2-serial-input-pulse-density-modulator)に従い、`bio-loader` で [program.bin](../program.bin) をBIOに転送します。USBを抜いて配線し、つなぎ直してから試験を始めます。

終了時は `test serialpdm level 0` を実行し、TICKを少なくとも1回待ちます。`test serialpdm stop`、`test serialpdm close` の順に実行し、`Host pads released` が表示されたらCtrl+Cを押します。`stop` は直前の出力を保持します。

端子の解放に失敗した場合は `test serialpdm close` を再実行します。[トラブル対処と元の構成への復元](../../../README_ja.md#recovery)

## ビルド記録

[apps.uf2.sha256](apps.uf2.sha256) は[記録したビルド](../../../docs/practical/preflight.md)のアプリの照合値です。書き込み用のUF2は含まれていません。手順1.2と同じPowerShellで次を実行すると、今回の `apps.uf2` のSHA-256を確認できます。ビルド時刻やツールチェーンによって値が変わることがあります。

```powershell
Get-FileHash -LiteralPath "$Release/apps.uf2" -Algorithm SHA256
```

Dabao実機での書き込み、USB応答、電気的動作は **NOT_TESTED** です。
