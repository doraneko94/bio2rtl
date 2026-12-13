# WindowsとWSLの環境構築

[READMEに戻る](../README_ja.md#environment) · [English](SETUP_en.md)

**Dabao、FPGA、市販の専用ICの比較はWindowsで進めます。** Xschemで図面を開く段階でWSLを使います。

| 目的 | 用意する環境 | 最初に読む手順 |
|---|---|---|
| DabaoでカウンタやPDMを動かす | WindowsのPowerShell | [Windowsの準備](#windows) |
| 同梱の `top.bit` をULX3Sに書き込む | WindowsのPowerShell | [openFPGALoader](#programmer) |
| 専用ICを配線して比較する | WindowsのブラウザとPowerShell | [部品と配線表](../README_ja.md#demo-ic) |
| 同梱の回路図を開く | ISHI会のWSLとXschem | [WSLの登録](#ishi) → [PDKの確認](#pdk) → [回路図を開く](../README_ja.md#demo-asic) |
| `spec` で部品を選ぶ、`check` で設定を調べる、`deploy` でRTLを生成する | 通常のUbuntu WSLで十分 | [Ubuntuの準備](#ubuntu) → [Rustの準備](#rust) |
| `bio2rtl build` で専用回路を生成し、`.sch` をXschemで開く | ISHI会のOpenSUSI-TR10用WSLを推奨 | [ISHI会のイメージを登録](#ishi) → [Rustの準備](#rust) → [PDKの確認](#pdk) |
| シミュレーションやFPGA合成を再現する | 選んだWSLに必要なツールを追加 | [工程別の追加ツール](#tools) |
| 同梱のHTMLレポートを読む | Windowsのブラウザ。GitやWSLの導入は不要 | [提出版のZIPを取得](../README_ja.md#get-files) → [レポートを開く](../README_ja.md#reports) |

以下の手順は提出用ブランチ `submission/hackathon-2026` を対象とします。WindowsとWSLでそれぞれ作業する場合は、[同じ版を両方に取得](../README_ja.md#get-files)してください。

`cargo build` はRustで書かれた**ツール本体**を作ります。`bio2rtl build` はBIOプログラムから**専用回路**を作ります。後者も回路の生成だけなら外部PDKは不要です。ISHI会の環境を推奨する理由は、生成した回路図を同じ環境で開き、TR-1umのセルを参照して配線を確認できるためです。

<a id="windows"></a>

## WindowsでDabaoを使う

**WindowsのPowerShell** で作業します。WSLにインストールしたRustやPythonとは別に、Windows側のツールを使います。

1. [Git for Windows](https://git-scm.com/downloads/win) をインストールします。
2. [Rust](https://rustup.rs/) のWindows用インストーラーで安定版を導入します。案内が出たらVisual StudioのC++ビルドツールも入れます。RustとCargoはDabaoのメインCPUで動く `apps.uf2` を作るために使います。
3. [Python](https://www.python.org/downloads/windows/) と [pipx](https://pipx.pypa.io/stable/how-to/install-pipx.html) を用意します。修正版のbio-loaderはPython 3.11と3.13で[インストール試験](https://github.com/doraneko94/bio-loader/actions/runs/49062455829)に合格しています。pipxが未導入なら次を実行します。`py` が使えず `python` が使える環境では、両行の `py` を `python` に置き換えます。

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

[ファイルを取得](../README_ja.md#get-files)して、[Dabaoの準備](../README_ja.md#dabao)へ進みます。デモ別の手順がXousを専用フォルダに取得します。初回ビルドでXous用のコンパイラの導入を求められたら、表示に従います。手動で導入する場合は、デモ手順で作成したXousの作業フォルダ（`$Work`）で [`cargo xtask install-toolkit`](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/xtask/src/main.rs#L242) を実行します。

- **書き込み前**　[固定したXousの説明](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md)で、loader・kernel・アプリの版を確認してください。READMEの `apps.uf2` だけを更新する手順は、対応するloaderとkernelが導入済みのボードを想定しています。
- **BIOの転送**　[修正版bio-loaderの導入・更新](../README_ja.md#bio-loader)とCOMポートの確認はPowerShellで行います。`Console ready` が出てからの `test …` はDabaoへの入力です。Ctrl+CでPowerShellに戻ります。

<a id="programmer"></a>

### ULX3Sに書き込む場合だけ

**WindowsのPowerShell** で [openFPGALoader](https://github.com/trabucayre/openFPGALoader) を使います。導入済みなら `openFPGALoader --version` で確認します。未導入の場合は、例えば [OSS CAD SuiteのWindows x64版](https://github.com/YosysHQ/oss-cad-suite-build/releases)に含まれる実行ファイルを使えます。`C:\Tools\oss-cad-suite` に展開した場合は、書き込みに使うPowerShellで次を実行します。

```powershell
. C:\Tools\oss-cad-suite\environment.ps1
openFPGALoader --version
```

[ULX3Sの書き込み手順](../README_ja.md#demo-fpga)で同梱の `top.bit` を使う場合、合成ツールの実行やWSLの準備は不要です。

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

同梱の回路図を開く場合は、[PDKの確認](#pdk)に進みます。回路を作り直すときは続けてRustを準備します。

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

[WSLのホームディレクトリにリポジトリを取得](../README_ja.md#get-files)し、以降はその直下から実行します。通常の `spec` とRTL生成だけなら、[再生成ガイドのビルド手順](REBUILD_ja.md#build-cli)へ進みます。Python、外部PDK、FPGA合成ツールはこの段階では不要です。

Windowsの `C:\Python\bio2rtl` はWSLから `/mnt/c/Python/bio2rtl` として参照できます。回路図の生成ではLinuxのシンボリックリンクを使うため、作業にはWSLのホームに取得したコピーを推奨します。WindowsとWSLの両方に取得した場合は、それぞれで `git rev-parse --short HEAD` を実行すると、同じ版か確認できます。

<a id="install-cli"></a>

### 自分のプロジェクトからbio2rtlを呼び出す場合

**WSLのBash** で、取得したbio2rtlのルートから実行します。READMEのデモではビルド先を直接指定するため、このインストールは省略できます。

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
| 1．アセンブリから再生成する場合だけ | `binutils-riscv64-linux-gnu` | `riscv64-linux-gnu-objdump --version` |
| 2．時間条件を含む回路の検証 | SAT・ABCが使えるYosys | `yosys -V`、`yosys -p "help sat; help abc"` |
| 3．ULX3Sの合成・配置配線 | Yosys、nextpnr-ecp5、Project Trellisのecppack | `command -v yosys nextpnr-ecp5 ecppack` |
| 4．回路図の表示と照合 | Xschem、TR-1um PDK | [PDKの確認](#pdk) |

手順1で不足するツールはUbuntuで次のように導入できます。`build-essential` と `curl` は[Rustの準備](#rust)で導入済みです。公式bio-simの初回ビルドではヘッダーの取得にネットワーク接続を使います。

```bash
sudo apt install -y python3 verilator zlib1g-dev
```

アセンブリから作るとき、または `no RISC-V objdump found` と表示されたときだけ `sudo apt install -y binutils-riscv64-linux-gnu` を実行します。

手順2・3のツールは [OSS CAD Suite](https://github.com/YosysHQ/oss-cad-suite-build#installation) のLinux版に含まれます。CPUに合う版を取得し、WSLのホームに `oss-cad-suite` として展開した場合は、使用するBashで `source "$HOME/oss-cad-suite/environment"` を実行します。すでに必要なツールが使える場合は追加導入を省けます。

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

[同梱の回路図を開く](../README_ja.md#demo-asic)場合、ここまでで準備は完了です。セルが表示されなければ、PDKのパスと `prepare_demo_xschem.sh` の出力を確認してください。

### カウンタの回路図を生成して開く

**ISHI会のWSLのBash** で、[CLIのインストール](#install-cli)と上記のPDKの確認を済ませ、リポジトリ直下で実行します。回路図を見るだけならシミュレーションやFPGA合成は省略できます。

```bash
D=examples/counter_capture_8bit
mkdir -p build
OUT="$(mktemp -d "$PWD/build/counter-view.XXXXXX")"
bio2rtl build "$D/counter.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl counter_core.sch)
```

Xschemに `counter_core.sch` が表示されます。同梱の `counter_capture_8bit_core.sch` とは入力ファイルの名前が異なるため、出力名も変わります。配線の照合には[再生成ガイド](REBUILD_ja.md#rebuild)の手順1、2、4を使います。

<a id="c-tools"></a>

## CソースからBIOプログラムを作る場合だけ

**WSLのBash** で、リポジトリ直下から実行します。同梱の2つのデモや `.dis` の解析には不要です。[セットアップスクリプト](../tools/setup_bio2rtl_env.sh)はLinux用の `.venv` を使い、互換性のない既存の `.venv` があると削除して作り直します。別の用途で使っている場合は専用の作業コピーを用意してください。

```bash
bash tools/setup_bio2rtl_env.sh
source .venv/bin/activate
bio2rtl run-bio-sim-example ../bio-sim set_after_3_rises
```

スクリプトは仮想環境にbio2rtlとZigを導入し、既定では隣の `../bio-sim` を使います。次回は同じ作業コピーで `source .venv/bin/activate` を実行します。
