# Set up Windows and WSL

[Back to the README](../README.md#environment) · [日本語](SETUP.md)

**Run the Dabao, FPGA and discrete IC comparisons in Windows.** Switch to WSL to view the schematics in Xschem.

| Goal | Environment | Start here |
|---|---|---|
| Run the counter or PDM on Dabao | Windows PowerShell | [Windows setup](#windows) |
| Load the included `top.bit` onto ULX3S | Windows PowerShell | [openFPGALoader](#programmer) |
| Wire and compare the discrete ICs | Windows browser and PowerShell | [Parts and wiring](../README.md#demo-ic) |
| Open the bundled schematic | ISHI-kai WSL and Xschem | [Import WSL](#ishi) → [Check the PDK](#pdk) → [Open the schematic](../README.md#demo-asic) |
| Compare parts with `spec`, validate settings with `check` or generate RTL with `deploy` | Standard Ubuntu on WSL | [Install Ubuntu](#ubuntu) → [Set up Rust](#rust) |
| Generate a circuit with `bio2rtl build` and open the `.sch` in Xschem | ISHI-kai OpenSUSI-TR10 on WSL recommended | [Import the image](#ishi) → [Set up Rust](#rust) → [Check the PDK](#pdk) |
| Reproduce simulation or FPGA synthesis | Add tools to your chosen WSL distribution | [Tools by stage](#tools) |
| Read the included HTML reports | Windows browser only | [Download the submission ZIP](../README.md#get-files) → [Open the reports](../README.md#reports) |

These instructions use `submission/hackathon-2026`. If you work in both Windows and WSL, [check out the same revision in both environments](../README.md#get-files).

`cargo build` compiles **the bio2rtl tool** from Rust. `bio2rtl build` generates **a dedicated circuit** from a BIO program. Circuit generation alone works without an external process design kit (PDK). We recommend the ISHI-kai image so Xschem can use the TR-1um cells and check the generated schematic in the same environment.

<a id="windows"></a>

## Set up Windows for Dabao

Use **Windows PowerShell**. Install the Windows versions of Rust and Python even if you already use them in WSL.

1. Install [Git for Windows](https://git-scm.com/downloads/win).
2. Install stable [Rust](https://rustup.rs/) for Windows, including the Visual Studio C++ build tools if prompted. Rust and Cargo build `apps.uf2` for the main CPU on Dabao.
3. Install [Python](https://www.python.org/downloads/windows/) and [pipx](https://pipx.pypa.io/stable/how-to/install-pipx.html). The patched bio-loader [passed packaging tests](https://github.com/doraneko94/bio-loader/actions/runs/49062455829) with Python 3.11 and 3.13. If you need pipx, run the commands below. If your Python command is `python`, substitute it for `py` on both lines.

```powershell
py -m pip install --user pipx
py -m pipx ensurepath
```

Reopen PowerShell and check that each command prints a version.

```powershell
git --version
rustc --version
cargo --version
pipx --version
```

[Get the files](../README.md#get-files) and follow [Test the program on Dabao](../README.md#dabao). Each demo guide downloads its own Xous checkout. Follow the compiler installation prompt on the first build. For manual setup, run [`cargo xtask install-toolkit`](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/xtask/src/main.rs#L242) in the Xous directory created by that guide (`$Work`).

- **Before flashing**, check the loader, kernel and application revisions against the [pinned Xous instructions](https://github.com/doraneko94/xous-core/blob/3fb952f0f81d83ed8dd44f57a6a68ec42f298578/README-baochip.md). The README updates only `apps.uf2` and assumes a compatible loader and kernel are already installed.
- **For BIO uploads**, [install or update the patched bio-loader](../README.md#bio-loader) and identify the COM port in PowerShell. After `Console ready`, enter `test …` commands in the Dabao console. Press Ctrl+C at the prompt to return to PowerShell.

<a id="programmer"></a>

### Only for programming ULX3S

Use [openFPGALoader](https://github.com/trabucayre/openFPGALoader) in **Windows PowerShell**. If installed, check it with `openFPGALoader --version`. Otherwise, one option is the executable in [OSS CAD Suite for Windows x64](https://github.com/YosysHQ/oss-cad-suite-build/releases). If you extracted it to `C:\Tools\oss-cad-suite`, run these commands in the PowerShell session you will use to program the board.

```powershell
. C:\Tools\oss-cad-suite\environment.ps1
openFPGALoader --version
```

When [programming ULX3S](../README.md#demo-fpga) with the included `top.bit`, you can skip synthesis and WSL setup.

<a id="wsl"></a>

## Choose one WSL distribution

In **Windows PowerShell**, run `wsl --list --verbose` if WSL is installed. If your chosen distribution already shows `2` under `VERSION`, launch it and skip to [Rust setup](#rust). For a first installation, run the appropriate WSL install command below in an administrator PowerShell and restart if prompted. See [Microsoft’s WSL installation guide](https://learn.microsoft.com/en-us/windows/wsl/install).

<a id="ubuntu"></a>

### Standard Ubuntu on WSL

[Check your WSL distributions](#wsl). If you need Ubuntu, run this command in **Windows PowerShell as administrator**. Restart Windows if prompted.

```powershell
wsl --install -d Ubuntu
```

Set your Linux username and password on first launch. Next time, use `wsl -d Ubuntu`, substituting the registered name if it differs. Continue to [Rust setup](#rust).

<a id="ishi"></a>

### ISHI-kai OpenSUSI-TR10 on WSL

[Check your WSL distributions](#wsl). If WSL itself is missing, run `wsl --install --no-distribution` in **Windows PowerShell as administrator** and restart if prompted. Register the image in PowerShell under your usual Windows account.

1. In [ISHI-kai’s WSL Image list](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript#wsl-image), choose the entry containing **OpenSUSI-TR10 (Tokai Rika)**. The list also contains a separate image called TR10.
2. Extract the archive to its permanent location. Open PowerShell in the folder containing `ext4.vhdx`. WSL will keep using that file as its virtual disk. Leave it in place.
3. Register the image once. The example uses `ISHI-TR10` as its name. Choose another name if it is taken.

```powershell
wsl --import-in-place ISHI-TR10 .\ext4.vhdx
wsl --list --verbose
wsl -d ISHI-TR10 -u ishi-kai
```

On subsequent launches, run only the last line. Use the username listed on the download page. Xschem requires [Linux GUI support in WSL 2](https://learn.microsoft.com/en-us/windows/wsl/tutorials/gui-apps) to display its window.

To open a bundled schematic, [check the PDK](#pdk). To regenerate a circuit, continue with Rust setup.

<a id="rust"></a>

## Set up Rust in your chosen distribution

**Switch to Bash in WSL.** These steps also work on native Ubuntu. In WSL, `echo "$WSL_DISTRO_NAME"` identifies the current distribution.

```bash
sudo apt update
sudo apt install -y git curl build-essential
```

If this distribution does not have Rust, follow the [official WSL installation instructions](https://rust-lang.org/tools/install/) in Bash. With the default installation directory, use the following commands.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

If you already use rustup, `rustup update stable` updates the stable toolchain. Check the versions in the same shell.

```bash
git --version
rustc --version
cargo --version
cc --version
```

[Clone the repository under your Linux home directory](../README.md#get-files). Run subsequent commands from the repository root. For ordinary `spec` reports and RTL generation, continue to the [build instructions](REBUILD.md#build-cli). You can skip Python, an external PDK and FPGA synthesis tools for these steps.

A Windows checkout at `C:\Python\bio2rtl` is visible in WSL as `/mnt/c/Python/bio2rtl`. We recommend a checkout in the Linux home directory for the symbolic links used by the schematic tools. If you have two checkouts, run `git rev-parse --short HEAD` in each to check that they use the same revision.

<a id="install-cli"></a>

### Install the CLI for your own projects

Run these commands from the bio2rtl repository root in **WSL Bash**. The README demos call the local executable directly, so this installation is optional.

```bash
cargo install --locked --path . --bin bio2rtl
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
bio2rtl --version
bio2rtl check examples/counter_capture_8bit/counter.dis -c examples/counter_capture_8bit/project.toml
```

The last command should print `CONFIG PASS` and `project: counter`. This checks that the installed CLI can read the bundled counter project.

You can now use the [CLI commands](CLI.md) from your own project. Supply a disassembly containing machine code as `program.dis`. See [project configuration](TOML.md) for the settings used by `check` and `build`.

For a listing-only project, run `bio2rtl spec counter.dis` and `bio2rtl deploy counter.dis`. The results are under `build/counter/{spec,deploy}/`.

<a id="tools"></a>

## Add tools for the stages you want to reproduce

Use **WSL Bash**. The [reproduction steps](REBUILD.md#rebuild) share files and shell variables. If you plan to run stage 2 or later, we recommend starting in the ISHI-kai distribution so you can stay in one shell.

| Stage | Additional tools | Check |
|---|---|---|
| 1. Official bio-sim | Python 3.10 or newer, Verilator, GNU Make, C++ compiler, curl | `python3 --version`, `verilator --version`, `make --version`, `g++ --version` |
| 1. Reassembly only | `binutils-riscv64-linux-gnu` | `riscv64-linux-gnu-objdump --version` |
| 2. Timing checks | Yosys with SAT and ABC | `yosys -V`, `yosys -p "help sat; help abc"` |
| 3. ULX3S synthesis and place and route | Yosys, nextpnr-ecp5, Project Trellis ecppack | `command -v yosys nextpnr-ecp5 ecppack` |
| 4. View and check a schematic | Xschem and the TR-1um PDK | [Check the PDK](#pdk) |

On Ubuntu, install any missing stage 1 tools below. [Rust setup](#rust) already includes `build-essential` and `curl`. The first bio-sim build needs network access to fetch a header.

```bash
sudo apt install -y python3 verilator zlib1g-dev
```

Run `sudo apt install -y binutils-riscv64-linux-gnu` only if you need to reassemble the program or see `no RISC-V objdump found`.

The Linux build of [OSS CAD Suite](https://github.com/YosysHQ/oss-cad-suite-build#installation) includes the tools for stages 2 and 3. If needed, download the archive for your CPU and extract it as `oss-cad-suite` in your WSL home directory. Run `source "$HOME/oss-cad-suite/environment"` in the Bash session you will use.

<a id="pdk"></a>

### Locate the TR-1um cells for Xschem

In **Bash in ISHI-kai WSL**, run `command -v xschem` from the repository root. Once it prints the executable path, locate the PDK that supplies the standard-cell schematics and symbols.

```bash
echo "$PDK_ROOT"
echo "$PDK"
```

The [demo setup script](../examples/prepare_demo_xschem.sh) looks for `$PDK_ROOT/libs.tech/xschem` or `$PDK_ROOT/$PDK/libs.tech/xschem`. Keep an existing working configuration. For example, if your cells are in `$HOME/pdk/TR-1um/libs.tech/xschem`, use the following settings.

```bash
export PDK_ROOT="$HOME/pdk"
export PDK="TR-1um"
ls "$PDK_ROOT/$PDK/libs.tech/xschem"
```

**Only if the PDK is missing**, run the following from the repository root. If you already fetched this revision under `build/practical-pdk`, run just the final `export` line.

```bash
git clone https://github.com/OpenSUSI/TR-1um.git build/practical-pdk
git -C build/practical-pdk checkout --detach 44dc1c55c6d68d167c505721643c7a3a7e49e9c2
export PDK_ROOT="$PWD/build/practical-pdk"
```

You can now [open the bundled schematic](../README.md#demo-asic). If cells are missing, check the PDK paths and messages from `prepare_demo_xschem.sh`.

### Generate and open the counter schematic

In **Bash in the ISHI-kai distribution**, [install the CLI](#install-cli) and check the PDK above. Run the following commands at the repository root. You can skip simulation and FPGA synthesis to view the schematic.

```bash
D=examples/counter_capture_8bit
mkdir -p build
OUT="$(mktemp -d "$PWD/build/counter-view.XXXXXX")"
bio2rtl build "$D/counter.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl counter_core.sch)
```

Xschem opens `counter_core.sch`. The bundled sheet is called `counter_capture_8bit_core.sch` because the original input name differed. To compare connections, follow stages 1, 2 and 4 of the [rebuild guide](REBUILD.md#rebuild).

<a id="c-tools"></a>

## Only for compiling C sources into BIO programs

Run these commands from the repository root in **WSL Bash**. Skip this step for the bundled demos and for analyzing existing `.dis` files. The [setup script](../tools/setup_bio2rtl_env.sh) deletes and recreates an incompatible `.venv`. Use a separate checkout if that directory is in use by another project.

```bash
bash tools/setup_bio2rtl_env.sh
source .venv/bin/activate
bio2rtl run-bio-sim-example ../bio-sim set_after_3_rises
```

The script installs bio2rtl and Zig in the virtual environment and uses the adjacent `../bio-sim` by default. In later sessions, run `source .venv/bin/activate` from this checkout.
