# Windows and WSL setup

[日本語](SETUP.md)

The [README](../README.md) walks through the counter from C to hardware. Use this page to install or check individual tools.

| Task | Environment | Tools |
|---|---|---|
| Compile C for the BIO | WSL | bio-sim, Zig, Python, RISC-V objdump |
| Analyze functions and generate SystemVerilog | WSL | Rust, Cargo, bio2rtl |
| Synthesize, place and route for the FPGA | WSL | Yosys, nextpnr-ecp5, ecppack |
| Build, program and control Dabao | Windows | Git, Rust, Python, pipx, bio-loader, Tera Term |
| Program the ULX3S | Windows Command Prompt | openFPGALoader from OSS CAD Suite |
| Generate and view TR-1um circuits | ISHI-kai WSL recommended | bio2rtl, Yosys 0.33 from Ubuntu 24.04, Xschem, TR-1um PDK |

Keep the bio2rtl checkout in WSL. The paths `/mnt/c/bio-demo` and `C:\bio-demo` refer to the same folder. Copy only the files needed by Windows into it.

<a id="windows"></a>

## Set up Windows for Dabao

Use bio-loader from **Windows PowerShell** to upload machine code and [Tera Term](https://github.com/TeraTermProject/teraterm/releases) to control Dabao. Disconnect Tera Term from Dabao's COM port before each upload.

1. Install [Git for Windows](https://git-scm.com/downloads/win).
2. Install stable [Rust](https://rustup.rs/) for Windows, including the Visual Studio C++ build tools if prompted. Rust and Cargo build the Xous loader, kernel and demo console for the main CPU on Dabao.
3. Install [Python](https://www.python.org/downloads/windows/) and [pipx](https://pipx.pypa.io/stable/how-to/install-pipx.html). The patched bio-loader [passed packaging tests](https://github.com/doraneko94/bio-loader/actions/runs/49170080176) with Python 3.11 and 3.13. If you need pipx, run the commands below. If your Python command is `python`, substitute it for `py` on both lines.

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

In Tera Term, choose **New connection → Serial** and select Dabao's port. To match bio-loader, use `1000000` bps, 8 data bits, no parity, 1 stop bit and no flow control. Set the receive newline to `AUTO` and the transmit newline to `LF`. If characters go missing, type commands by hand one line at a time.

> **Use a development Dabao.** The first boot of a developer-signed image erases the original device secrets and permanently records the transition to developer mode. Restoring the original UF2 files cannot undo this change. [Xous security model](https://github.com/betrusted-io/xous-core/blob/dev/README-baochip.md#security-model)

Follow any prompts to install the Xous tools during the build. For manual installation, run `cargo xtask install-toolkit` in `xous-core`.

<a id="programmer"></a>

### Only for programming ULX3S

If you need `openFPGALoader` on Windows, use PowerShell to download the Windows x64 build of OSS CAD Suite into the README workspace at `C:\bio-demo` and extract it to `C:\Tools`.

```powershell
cd C:\bio-demo
curl.exe -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-windows-x64-20261214.tgz
New-Item -ItemType Directory -Path C:\Tools -Force
tar.exe -xzf .\oss-cad-suite-windows-x64-20261214.tgz -C C:\Tools
```

Run the following line in PowerShell to start the OSS CAD Suite Command Prompt. If a previous attempt to load `environment.ps1` raised `PSSecurityException`, resume here. You can keep your current PowerShell execution policy.

```powershell
C:\Tools\oss-cad-suite\start.bat
```

Check the tool version in the Command Prompt that opens.

```bat
openFPGALoader --version
```

Use that Command Prompt to program the ULX3S. Type `exit` to return to PowerShell when finished.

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

Clone the submission branch under your Linux home directory. Schematic generation uses Linux symbolic links.

```bash
cd ~
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd ~/bio2rtl
```

<a id="install-cli"></a>

### Install the CLI

Run these commands from the bio2rtl repository root in **WSL Bash**. Skip installation if you completed step 1 of the README.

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
| C disassembly and reassembly | `binutils-riscv64-linux-gnu` | `riscv64-linux-gnu-objdump --version` |
| 2. Timing checks | Yosys with SAT and ABC | `yosys -V`, `yosys -p "help sat; help abc"` |
| 3. ULX3S synthesis and place and route | Yosys, nextpnr-ecp5, Project Trellis ecppack | `command -v yosys nextpnr-ecp5 ecppack` |
| 4. View and check a schematic | Xschem and the TR-1um PDK | [Check the PDK](#pdk) |

On Ubuntu, install any missing stage 1 tools below. [Rust setup](#rust) already includes `build-essential` and `curl`. The first bio-sim build needs network access to fetch a header.

```bash
sudo apt install -y python3 verilator zlib1g-dev
```

To generate a `.dis` file from C, install objdump with `sudo apt install -y binutils-riscv64-linux-gnu`.

### Use OSS CAD Suite in WSL

Run `bio2rtl deploy` for the counter in the regular WSL shell where you installed the CLI in step 1. If the prompt shows `(OSS CAD Suite)`, open a fresh tab for the same distribution. If Bash cannot find `bio2rtl`, try `"$HOME/.cargo/bin/bio2rtl" --version` at the default installation path. If it prints a version, run `export PATH="$HOME/.cargo/bin:$PATH"` to put the CLI on your search path.

Run these commands once in WSL Bash to download the Linux x64 archive to your home directory and extract it.

```bash
cd "$HOME"
curl -fL --retry 3 -O https://github.com/YosysHQ/oss-cad-suite-build/releases/download/2026-12-14/oss-cad-suite-linux-x64-20261214.tgz &&
tar -xzf oss-cad-suite-linux-x64-20261214.tgz
```

Use OSS CAD Suite for FPGA synthesis, placement and routing. These commands affect only the current Bash session.

```bash
export PATH="$HOME/oss-cad-suite/bin:$PATH"
command -v bio2rtl yosys nextpnr-ecp5 ecppack
```

### Install Yosys for TR-1um builds

On the ISHI-kai OpenSUSI-TR10 image (Ubuntu 24.04), install Yosys 0.33.

```bash
sudo apt update
sudo apt install -y yosys
/usr/bin/yosys -V
```

Yosys 0.49 introduced `$scopeinfo` hierarchy metadata in the default JSON output. The current mapper treats it as a TR-1um cell and stops with `unmapped cell $scopeinfo`. Prefix `bio2rtl build` with `BIO2RTL_PROOF_YOSYS=/usr/bin/yosys` to use the Ubuntu package for that build only.

If `compile-workspace` reports `No such file or directory (os error 2)`, check `/usr/bin/yosys -V` first. If Yosys starts but the error persists, repeat the build with `--keep-work -v`. The directory shown after `WORK:` retains the intermediate files.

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

If cells are missing, check the PDK paths and messages from `prepare_demo_xschem.sh`.

### Generate a schematic from the bundled assembly version

In **Bash in the ISHI-kai distribution**, [install the CLI](#install-cli), install Yosys 0.33 and check the PDK as described above. Run the following commands at the repository root. You can skip simulation and FPGA synthesis to view the schematic.

```bash
D=examples/counter_capture_8bit
mkdir -p build
OUT="$(mktemp -d "$PWD/build/counter-view.XXXXXX")"
BIO2RTL_PROOF_YOSYS=/usr/bin/yosys \
  bio2rtl build "$D/counter.dis" -c "$D/project.toml" --build-dir "$OUT/mapped"
bash examples/prepare_demo_xschem.sh "$OUT/mapped/xschem"
(cd "$OUT/mapped/xschem" && xschem --rcfile xschemrc.bio2rtl counter_core.sch)
```

Xschem opens `counter_core.sch`. The bundled sheet is called `counter_capture_8bit_core.sch` because the original input name differed. To compare connections, follow stages 1, 2 and 4 of the [rebuild guide](REBUILD.md#rebuild).

<a id="c-tools"></a>

## Compiling C for the BIO

Install `python3-venv` and `binutils-riscv64-linux-gnu` in WSL. Step 1 in the README uses the official bio-sim revision `7e9c961` and Zig 0.16.0. Each module gets its own directory under `~/bio-sim/sw/` containing `main.c`. If the build skips the `.dis` file, check `riscv64-linux-gnu-objdump --version` and rebuild.

[Six C sources and build examples](../examples/BIO_SIM_SOURCES.md)
