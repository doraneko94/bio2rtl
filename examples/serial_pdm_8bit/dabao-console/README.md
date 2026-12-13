# serial_pdm_8bit 用のDabaoコンソール

**WindowsのPowerShellで作業します。** [Windowsの環境構築](../../../docs/SETUP.md#windows) · [ファイルの取得](../../../README_ja.md#get-files) · [PDMの転送と配線](../../../README_ja.md#demo-2-serial-input-pulse-density-modulator)

`apps.uf2` はDabaoのメインCPUで試験信号を出すためのアプリです。BIOには別途、[修正版bio-loader](../../../README_ja.md#bio-loader)で `program.bin` を転送します。どちらもWindowsで作業できます。

## Windowsでビルドする

[Xousの手順](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md)でloaderとkernelの互換性を確認し、復元用の元のUF2を保存してください。Windows側のbio2rtlのルートで以下を実行します。Xousは一時フォルダに新しく取得します。`$Uf2` と復元用の変数を使うため、書き込みと復元も同じPowerShellで行います。

```powershell
$Demo = (Resolve-Path examples/serial_pdm_8bit/dabao-console).Path
$Work = Join-Path $env:TEMP ("xous-serialpdm-" + [guid]::NewGuid())
git clone https://github.com/doraneko94/xous-core.git $Work
git -C $Work checkout --detach 3fb952f0f81d83ed8dd44f57a6a68ec42f298578
if ($LASTEXITCODE) { throw "checkout failed" }
$Rel = 'apps-dabao/dabao-console/src/cmds'
$Dst = Join-Path $Work $Rel
$Backup = "$Work-original"
Copy-Item -Recurse $Dst $Backup
Copy-Item "$Demo/replacement/$Rel/test.rs" "$Dst/test.rs"
Copy-Item "$Demo/replacement/$Rel/serialpdm.rs" "$Dst/serialpdm.rs"
Push-Location $Work
cargo xtask dabao dabao-console
if ($LASTEXITCODE) { throw "build failed" }
$Uf2 = (Resolve-Path target/riscv32imac-unknown-xous-elf/release/apps.uf2).Path
Get-FileHash $Uf2
Pop-Location
```

`Get-FileHash` の結果は[このデモのビルド時のSHA-256](apps.uf2.sha256)と比較できます。ハッシュはツールチェーンやビルド環境によって変わることがあります。[ビルドの記録](../../../docs/practical/preflight.md) · [置換ソース](replacement/apps-dabao/dabao-console/src/cmds/)

## 書き込み、操作、復元

1. 現在のDabaoで利用中のアプリUF2と対応するloader・kernelの版を控え、復元用UF2をPCに保存します。boot1のPROGボタンを押しながらUSBに接続し、`BAOCHIP` ボリュームを確認します。
2. 以下でアプリ領域へコピーします。転送完了を待ち、OSから安全に取り外してPROGで再起動します。実行モードではUSBシリアルになります。

```powershell
$Boot = Get-Volume -FileSystemLabel BAOCHIP
if (@($Boot).Count -ne 1 -or !$Boot.DriveLetter) { throw "Check the boot1 volume" }
Copy-Item $Uf2 "$($Boot.DriveLetter):\"
[IO.Ports.SerialPort]::GetPortNames()
```

3. **WindowsのPowerShell** で[修正版bio-loaderとCOMポート](../../../README_ja.md#bio-loader)を準備し、[PDMの転送・配線手順](../../../README_ja.md#demo-2-serial-input-pulse-density-modulator)に従います。`bio clk 50000` を確認してください。`Console ready` 以降の `test` コマンドは **Dabaoのコンソール** に入力します。IOXの予約に失敗した場合はパッドを使用中の機能を確認し、このデモが確保したパッドだけを解放してください。
4. 終了時は `test serialpdm stop`、`test serialpdm close` を実行してからCtrl+CでPowerShellへ戻ります。ボードのファームウェアを戻すときは手順1～2と同じboot1操作で保存した元のUF2をコピーします。元のBIOも同じローダーで復元します。
5. ソースを元に戻す場合は、**ビルド時と同じPowerShell** で次を実行します。独立した作業コピーをそのまま保存する場合、この操作は不要です。

```powershell
Copy-Item "$Backup/test.rs" "$Dst/test.rs"
if (Test-Path "$Backup/serialpdm.rs") { Copy-Item "$Backup/serialpdm.rs" "$Dst/serialpdm.rs" } else { Remove-Item "$Dst/serialpdm.rs" }
git -C $Work status --short
```

`test serialpdm close` で解放エラーが出た場合は、同じコマンドを再実行してください。成功するまでホスト端子の予約番号を保持します。 `test serialpdm stop` はTICKをLowで止め、最後のPDM出力を保持します。点灯中に確実に消灯するには `test serialpdm reset` を実行するか、LEVELを0にして1回以上TICKを入力してください。

UF2生成を確認しました。実機への書込み、USB応答、電気的動作は **NOT_TESTED** です。
