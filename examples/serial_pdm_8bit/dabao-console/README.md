# serial_pdm_8bit 用のDabaoコンソール

この版はホストGPIOを操作します。BIOの機械語、パッド、Quantum、コアの起動は通常の `bio-loader` で設定します。各フォルダの置換用ソースは単独で使用できます。ビルドしたアプリ構成は `dabao-console` です。既存環境に独自アプリ・テストコマンドがある場合、元のアプリ構成のUF2を保存してから試してください。[検証したXous環境とセットアップ](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md)

## Windowsでビルドする

XousのRustターゲットとDabao用ツールを導入したPCで、bio2rtlのルートからPowerShellを開きます。既存のxous-coreは参照元として使えます。以下では公開版を別の作業コピーへ取得します。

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

独立したクリーンビルドでは 706,048 bytes、SHA-256 `96bed393d104f695e181261b7d342ea10dbd507cd1c2d82e41c9355e02ea2315` でした。再ビルドのハッシュはツールチェーンとビルド環境にも依存します。作業先と配布用のファイルは同じ相対パスです。[置換ソース](replacement/apps-dabao/dabao-console/src/cmds/)

## 書き込み、操作、復元

1. 現在のDabaoで利用中のアプリUF2と対応するloader・kernelの版を控え、復元用UF2をPCに保存します。boot1のPROGボタンを押しながらUSBに接続し、`BAOCHIP` ボリュームを確認します。
2. 以下でアプリ領域へコピーします。転送完了を待ち、OSから安全に取り外してPROGで再起動します。実行モードではUSBシリアルになります。

```powershell
$Boot = Get-Volume -FileSystemLabel BAOCHIP
if (@($Boot).Count -ne 1 -or !$Boot.DriveLetter) { throw "Check the boot1 volume" }
Copy-Item $Uf2 "$($Boot.DriveLetter):\"
[IO.Ports.SerialPort]::GetPortNames()
```

3. 通常のローダーに `--quantum 50KHz`（周期20 µs）を指定して新しくアセンブルしたBIOを読み込みます。ログで `bio clk 50000` の送信を確認し、対話モードに入ります。ルートREADMEのStep 2にパッドとコマンドを記載しました。IOXの予約失敗時は競合する利用者を確認し、このデモが所有するパッドだけを解放します。ローダーにはプログラム保存機能があります。以前の保存済みBIOを使う場合は、元の機械語、パッド、周波数を控えてから書き換えてください。[実機接続と操作](../README.md)
4. 終了時は `test serialpdm stop`、`test serialpdm close` を実行してから端末を閉じます。ボードのファームウェアを戻すときは手順1～2と同じboot1操作で保存した元のUF2をコピーします。元のBIOも同じローダーで復元します。
5. ソースを元へ戻す場合は、以下を**その作業コピーだけで**実行します。独立クローンをそのまま保存することもできます。

```powershell
Copy-Item "$Backup/test.rs" "$Dst/test.rs"
if (Test-Path "$Backup/serialpdm.rs") { Copy-Item "$Backup/serialpdm.rs" "$Dst/serialpdm.rs" } else { Remove-Item "$Dst/serialpdm.rs" }
git -C $Work status --short
```

`test serialpdm close` で解放エラーが出た場合は、同じコマンドを再実行してください。成功するまでホスト端子の予約番号を保持します。 `test serialpdm stop` はTICKをLowで止め、最後のPDM出力を保持します。点灯中に確実に消灯するには `test serialpdm reset` を実行するか、LEVELを0にして1回以上TICKを入力してください。

UF2生成を確認しました。実機への書込み、USB応答、電気的動作は **NOT_TESTED** です。
