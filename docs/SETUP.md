# WindowsとWSLの環境構築

[English](SETUP_en.md)

カウンタをCから作って実機で試す手順は[日本語README](../README_ja.md)にまとまっています。このページはツールを個別に導入するときの補足です。

| 作業 | 環境 | 必要なもの |
|---|---|---|
| CからBIOの機械語を作る | WSL | bio-sim、Zig、Python、RISC-Vのobjdump |
| 機能解析とSystemVerilog生成 | WSL | Rust、Cargo、bio2rtl |
| FPGAの合成と配置配線 | WSL | Yosys、nextpnr-ecp5、ecppack |
| Dabaoへの書き込みと操作 | Windows | Git、Rust、Python、pipx、bio-loader、Tera Term |
| ULX3Sへの書き込み | Windowsのコマンドプロンプト | OSS CAD Suite付属のopenFPGALoader |
| TR-1um回路生成と図面の表示 | ISHI会のWSLを推奨 | bio2rtl、Ubuntu 24.04のYosys 0.33、Xschem、TR-1umのPDK |

bio2rtlはWSL側だけに取得します。`/mnt/c/bio-demo` と `C:\bio-demo` は同じフォルダです。Windows側で使うファイルだけをここにコピーします。

<a id="windows"></a>

## WindowsでDabaoを使う

WindowsのPowerShellからbio-loaderで機械語を転送します。Dabaoの操作には [Tera Term](https://github.com/TeraTermProject/teraterm/releases) を使います。転送前にTera TermでDabaoのCOMポートを閉じてください。

1. [Git for Windows](https://git-scm.com/downloads/win) をインストールします。
2. [Rust](https://rustup.rs/) のWindows用インストーラーで安定版を導入します。案内が出たらVisual StudioのC++ビルドツールも入れます。RustとCargoで、DabaoのメインCPU用にXousローダー、カーネル、デモ用コンソールをまとめてビルドします。
3. [Python](https://www.python.org/downloads/windows/) と [pipx](https://pipx.pypa.io/stable/how-to/install-pipx.html) を用意します。修正版のbio-loaderはPython 3.11と3.13で[インストール試験](https://github.com/doraneko94/bio-loader/actions/runs/49170080176)に合格しています。pipxが未導入なら次を実行します。`py` が使えず `python` が使える環境では、両行の `py` を `python` に置き換えます。

```powershell
py -m pip install --user pipx
py -m pipx ensurepath
```

PowerShellを開き直し、次の各行にバージョンが表示されることを確認します。

```powershell
git --version
rustc --version
cargo --version
pipx --version
```

Tera Termでは「新しい接続」→「シリアル」でDabaoのポートを選びます。bio-loaderに合わせる場合は `1000000` bps、データ8ビット、パリティなし、ストップビット1、フロー制御なしにします。改行は受信 `AUTO`、送信 `LF` です。入力が欠けるときは、まず貼り付けを避けて1行ずつ手で入力します。

> **初回は開発用のDabaoを使ってください。** 開発者鍵で署名したイメージを初めて起動すると、工場出荷時の秘密情報が消去され、開発用端末への移行が記録されます。元のUF2を書き戻しても復元できません。[Xousの公式説明](https://github.com/betrusted-io/xous-core/blob/dev/README-baochip.md#security-model)

Xousのビルド中にツールのインストールを求められたら、画面の案内に従います。手動で導入する場合は `xous-core` 直下で `cargo xtask install-toolkit` を実行します。

<a id="programmer"></a>

### ULX3Sに書き込む場合だけ

Windowsで `openFPGALoader` が使えない場合は、PowerShellでOSS CAD SuiteのWindows x64版を取得します。READMEの作業フォルダ `C:\bio-demo` でダウンロードし、`C:\Tools` に展開します。

```powershell
cd C:\bio-demo
curl.exe -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-windows-x64-20261214.tgz
New-Item -ItemType Directory -Path C:\Tools -Force
tar.exe -xzf .\oss-cad-suite-windows-x64-20261214.tgz -C C:\Tools
```

PowerShellで次の1行を実行し、OSS CAD Suiteのコマンドプロンプトを起動します。以前の手順で `environment.ps1` の読み込み時に `PSSecurityException` が出た場合も、ここから再開できます。PowerShellの実行ポリシーを変更する必要はありません。

```powershell
C:\Tools\oss-cad-suite\start.bat
```

起動したコマンドプロンプトでバージョンを確認します。

```bat
openFPGALoader --version
```

同じコマンドプロンプトでULX3Sを操作します。終了時は `exit` でPowerShellに戻ります。

<a id="wsl"></a>

## WSLを1つ選ぶ

**WindowsのPowerShell** で、WSLを導入済みなら `wsl --list --verbose` を実行します。使いたい環境が登録済みで `VERSION` が `2` なら、登録し直さずにその環境を起動し、[Rustの準備](#rust)へ進みます。初めてWSLを導入する場合は、以下のインストールコマンドを管理者のPowerShellで実行し、求められたら再起動します。[MicrosoftのWSL導入手順](https://learn.microsoft.com/ja-jp/windows/wsl/install)

<a id="ubuntu"></a>

### 通常のUbuntu WSLを使う場合

[登録済みのWSLを確認](#wsl)し、Ubuntuがなければ**管理者のPowerShell**でインストールします。再起動を求められたら、Windowsを再起動します。

```powershell
wsl --install -d Ubuntu
```

初回起動時にLinuxのユーザー名とパスワードを設定します。次回からは `wsl -d Ubuntu` で起動できます。登録名が異なる場合は一覧の名前を使います。[Rustの準備](#rust)へ進みます。

<a id="ishi"></a>

### ISHI会のOpenSUSI-TR10用WSLを使う場合

[登録済みのWSLを確認](#wsl)します。WSL自体が未導入なら、**管理者のPowerShell** で `wsl --install --no-distribution` を実行し、求められたら再起動します。以下の登録作業は普段使うWindowsアカウントのPowerShellで行います。

1. [ISHI会の配布ページの「WSL Image」](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image)で、名前に **OpenSUSI-TR10 (Tokai Rika)** を含むWSL版を選びます。似た名前の「TR10」もあるので注意してください。
2. アーカイブを常用する場所に展開し、`ext4.vhdx` が見えるフォルダでPowerShellを開きます。登録後もこのファイルが仮想ディスクとして使われます。移動や削除はしないでください。
3. 以下の例では登録名を `ISHI-TR10` とします。登録は初回だけです。既存の名前と重なる場合は別の名前を使ってください。

```powershell
wsl --import-in-place ISHI-TR10 .\ext4.vhdx
wsl --list --verbose
wsl -d ISHI-TR10 -u ishi-kai
```

次回からは最後の1行だけで起動します。ユーザー名は配布ページの記載に合わせてください。Xschemのウィンドウ表示には[WSL 2のGUIアプリ対応環境](https://learn.microsoft.com/ja-jp/windows/wsl/tutorials/gui-apps)が必要です。

<a id="rust"></a>

## 選んだWSLでRustを準備する

**ここからはWSLのBash** です。ネイティブのUbuntuでも同じ手順を使えます。`echo "$WSL_DISTRO_NAME"` で作業中のWSL名を確認できます。

```bash
sudo apt update
sudo apt install -y git curl build-essential
```

このWSLにRustがない場合は、Bashで[公式のWSL向けインストール手順](https://rust-lang.org/tools/install/)を実行します。標準のインストール先を使う場合は次の2行でRustとCargoを使えるようになります。

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

すでにrustupを使っている場合は `rustup update stable` で安定版を更新できます。次の4行で各ツールのバージョンを確認します。

```bash
git --version
rustc --version
cargo --version
cc --version
```

WSL側のホームディレクトリに提出ブランチを取得します。回路図の生成にはLinuxのシンボリックリンクを使います。

```bash
cd ~
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd ~/bio2rtl
```

<a id="install-cli"></a>

### CLIをインストールする

**WSLのBash** で、取得したbio2rtlのルートから実行します。READMEの手順1を実行済みなら再インストールは不要です。

```bash
cargo install --locked --path . --bin bio2rtl
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
bio2rtl --version
bio2rtl check examples/counter_capture_8bit/counter.dis -c examples/counter_capture_8bit/project.toml
```

最後の行で `CONFIG PASS` と `project: counter` が表示されれば、インストールしたCLIで同梱のカウンタの設定を読み取れています。

以降は作業先で [CLIのコマンド](CLI.md) を使えます。`program.dis` は機械語を含む逆アセンブル結果です。`check` や `build` に渡す設定は[プロジェクト設定](TOML.md)を参照してください。

機械語だけで始める場合は `bio2rtl spec counter.dis` と `bio2rtl deploy counter.dis` を実行します。結果は `build/counter/{spec,deploy}/` に保存されます。

<a id="tools"></a>

## 再生成する工程だけに必要なツールを追加する

**WSLのBash** で準備します。[ソースからの再現手順](REBUILD_ja.md#rebuild)は前の段階で作ったファイルとシェル変数を使います。手順2以降まで進むなら、最初からISHI会のWSLで作業すると途中で環境を移す必要がありません。

| 工程 | 追加するもの | 確認方法 |
|---|---|---|
| 1．公式bio-simで検証 | Python 3.10以上、Verilator、GNU Make、C++コンパイラ、curl | `python3 --version`、`verilator --version`、`make --version`、`g++ --version` |
| Cの逆アセンブル、アセンブリからの再生成 | `binutils-riscv64-linux-gnu` | `riscv64-linux-gnu-objdump --version` |
| 2．時間条件を含む回路の検証 | SAT・ABCが使えるYosys | `yosys -V`、`yosys -p "help sat; help abc"` |
| 3．ULX3Sの合成・配置配線 | Yosys、nextpnr-ecp5、Project Trellisのecppack | `command -v yosys nextpnr-ecp5 ecppack` |
| 4．回路図の表示と照合 | Xschem、TR-1um PDK | [PDKの確認](#pdk) |

手順1で不足するツールはUbuntuで次のように導入できます。`build-essential` と `curl` は[Rustの準備](#rust)で導入済みです。公式bio-simの初回ビルドではヘッダーの取得にネットワーク接続を使います。

```bash
sudo apt install -y python3 verilator zlib1g-dev
```

Cから `.dis` を生成するには `sudo apt install -y binutils-riscv64-linux-gnu` でobjdumpを導入します。

### WSLでOSS CAD Suiteを使う

カウンタの `bio2rtl deploy` は手順1でCLIをインストールした通常のWSLで実行します。プロンプトに `(OSS CAD Suite)` と表示されている場合は、同じWSLの新しいタブを開きます。`bio2rtl` が見つからない場合は、標準のインストール先にある `"$HOME/.cargo/bin/bio2rtl" --version` を試します。バージョンが表示されたら、`export PATH="$HOME/.cargo/bin:$PATH"` で検索パスに追加します。

初回はWSLのBashでLinux x64版をホームディレクトリにダウンロードして展開します。

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

FPGAの合成・配置配線にはOSS CAD Suiteを使います。次の設定は現在のBashにだけ適用されます。

```bash
export PATH="$HOME/oss-cad-suite/bin:$PATH"
command -v bio2rtl yosys nextpnr-ecp5 ecppack
```

### TR-1umの回路生成に使うYosysを準備する

ISHI会のOpenSUSI-TR10イメージ（Ubuntu 24.04）では、次のコマンドでYosys 0.33を導入します。

```bash
sudo apt update
sudo apt install -y yosys
/usr/bin/yosys -V
```

Yosys 0.49から、JSONに階層情報 `$scopeinfo` が標準で含まれます。現行のbio2rtlはこの情報もTR-1umのセルとして数えようとするため、`unmapped cell $scopeinfo` で停止します。`BIO2RTL_PROOF_YOSYS=/usr/bin/yosys` を `bio2rtl build` の前に付けると、このビルドだけUbuntu版を使えます。

`compile-workspace` で `No such file or directory (os error 2)` が出たら、まず `/usr/bin/yosys -V` で実行ファイルを確認します。起動できても同じエラーが続く場合は、ビルドコマンドに `--keep-work -v` を付けて再実行します。`WORK:` に表示されるディレクトリに中間ファイルが残ります。

<a id="pdk"></a>

### XschemからTR-1umのセルを参照する

**ISHI会のWSLのBash** で、リポジトリ直下から `command -v xschem` を実行します。実行ファイルの場所が表示されたら、標準セルの回路図や記号を収めたPDKの場所を確認します。

```bash
echo "$PDK_ROOT"
echo "$PDK"
```

[デモの準備スクリプト](../examples/prepare_demo_xschem.sh)は `$PDK_ROOT/libs.tech/xschem` または `$PDK_ROOT/$PDK/libs.tech/xschem` を探します。設定済みなら変更は不要です。例えば `$HOME/pdk/TR-1um/libs.tech/xschem` がある場合は次のように指定できます。

```bash
export PDK_ROOT="$HOME/pdk"
export PDK="TR-1um"
ls "$PDK_ROOT/$PDK/libs.tech/xschem"
```

**PDKがない場合だけ**、リポジトリ直下から次を実行します。すでに `build/practical-pdk` に取得してある場合は最後の `export` だけを実行します。

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

セルが表示されなければ、PDKのパスと `prepare_demo_xschem.sh` の出力を確認してください。

### 同梱のアセンブリ版から回路図を作る場合

**ISHI会のWSLのBash** で、[CLIのインストール](#install-cli)、Yosys 0.33の導入、PDKの確認を済ませ、リポジトリ直下で実行します。回路図を見るだけならシミュレーションやFPGA合成は省略できます。

```bash
D=examples/counter_capture_8bit
mkdir -p build
OUT="$(mktemp -d "$PWD/build/counter-view.XXXXXX")"
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  bio2rtl build "$D/counter.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl counter_core.sch)
```

Xschemに `counter_core.sch` が表示されます。同梱の `counter_capture_8bit_core.sch` とは入力ファイルの名前が異なるため、出力名も変わります。配線の照合には[再生成ガイド](REBUILD_ja.md#rebuild)の手順1、2、4を使います。

<a id="c-tools"></a>

## CソースからBIOプログラムを作る

WSLに `python3-venv` と `binutils-riscv64-linux-gnu` を用意します。READMEの手順1は公式bio-simの `7e9c961` とZig 0.16.0を使います。`~/bio-sim/sw/` に各モジュールのディレクトリを作り、`main.c` を置きます。`.dis` が生成されない場合は `riscv64-linux-gnu-objdump --version` を確認してからビルドし直します。

[6種類のCソースとビルド例](../examples/BIO_SIM_SOURCES.md)
