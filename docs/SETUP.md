# TR-1um用WSL環境とBIOのCツールチェーン

TR-1umを利用する場合には、ISHI会[`OpenEDA-PDK_SetupScript`](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript)が配布する**OpenSUSI-TR10用WSLイメージ**を必ず使用します。FPGA実装とbio2specの置換評価は一般的なUbuntu WSLで実行できます。[用途別のデモ](../README_ja.md)

## コンパイラのインストール

安定版Rustの `cargo` が使える環境で、リポジトリのルートから実行します。

```sh
cargo install --locked --path . --bin bio2rtl
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
bio2rtl build examples/set_after_3_rises/set_after_3_rises.dis --build-dir build/counter
```

インストールした実行ファイルと入力の `.dis`・`bio2rtl.toml` を別のディレクトリに置いても回路を生成・検証できます。以下のWSL環境ではCソースからの入力生成や、生成回路のXschemでの閲覧も行えます。

## Windows側

公式READMEの **“Image for WSL version of OpenSUSI-TR10 (Tokai Rika)”** を取得・展開し、PowerShellから登録します。公式README掲載例：

```powershell
wsl --import-in-place ubuntu2204_ishi-kai_EDA .\ubuntu2204_ishi-kai_EDA\ext4.vhdx
wsl -d ubuntu2204_ishi-kai_EDA
```

登録名を変更した場合は、以後その名前を使用してください。

## WSL側

bio2rtlリポジトリのルートで、初回に次を実行します。

```bash
bash tools/setup_bio2rtl_env.sh
source .venv/bin/activate
bio2rtl run-bio-sim-example ../bio-sim set_after_3_rises
```

セットアップは `.venv/bin/bio2rtl` にRust実行ファイルを配置します。仮想環境を有効にすると、`bio2rtl` が公式bio-simとZigを呼び出してCから命令列を生成し、その命令列を専用回路へ変換します。

既存の`.venv`がWindows用（`Scripts/python.exe`）などで、WSL/Linux用の`.venv/bin/python`を持たない場合は、その`.venv`を削除してWSL/Linux用に再作成します。

- `binutils-riscv64-linux-gnu` (`riscv64-linux-gnu-objdump`)
- Python virtual environment
- `ziglang`
- Baochip公式`bio-sim`（既に`../bio-sim`があれば再利用）

TR-1um PDKとEDAツールはOpenSUSI-TR10用イメージ側を使用します。`bio2rtl check/build`自体はPDKを直接参照しませんが、Xschem/ngspice、DRC/LVSまで同じ環境で続けられます。

PDKの探索に`/root`固定パスは使いません。標準では`$HOME/pdk/TR-1um`を使用するため、通常ユーザーで実行する場合はそのユーザーのhome以下にPDKがあればそのまま利用できます。別の場所にある場合は`PDK_ROOT`と`PDK`を指定します。`PDK_ROOT`は通常`TR-1um`を含む親directoryですが、`TR-1um` directoryそのものを指定する形式にも対応しています。

```bash
export PDK_ROOT="$HOME/pdk"
export PDK="TR-1um"
```

## `no RISC-V objdump found` が出る場合

```bash
sudo apt update
sudo apt install -y binutils-riscv64-linux-gnu
riscv64-linux-gnu-objdump --version
```

bio-simは`.dis`生成にRISC-V `objdump`を使用します。Windowsネイティブで別のbinutilsを用意するより、このWSL環境内で揃える方法を標準とします。

## Windows上の既存リポジトリを使う場合

たとえばWindowsの`C:\Python\bio2rtl`はWSLから通常、次で参照できます。

```bash
cd /mnt/c/Python/bio2rtl
```

ただし、速度とLinux toolchainとの相性を優先する場合は、bio2rtlとbio-simをWSL側のhome directoryへ置くことを推奨します。
