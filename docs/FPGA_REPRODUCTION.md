# Reproduce the ULX3S submission / ULX3S提出版の再現

Run the shell blocks in Bash on Linux/WSL, starting in a clean checkout or an extracted release source directory. Output directories must be new. Linux/WSLのbashで、取得したソースのルートから順に実行する。出力先には新しいディレクトリを使う。

## 1. Tools / 必要なツール

| Component | Tested source and purpose / 使用目的・取得先 |
|---|---|
| Rust/Cargo | Stable 1.100.1, 2024 edition, locked crates. Compiler, TR-1um mapping and report update use Rust. [rustup](https://rustup.rs/) |
| Verilator | v5.020 with C++ compiler, Make and Perl. Install this tag from source or use the corresponding distro package. Verilator uses LGPL-3.0 or Artistic-2.0. [Build prerequisites and installation](https://verilator.org/guide/latest/install.html) |
| Yosys, nextpnr, Trellis | ECP5 synthesis, routing and packing. Pinned YoWASP packages below bundle device data. Upstream Yosys and nextpnr use ISC licenses. See the tool and database notices for their components. [Yosys](https://github.com/YosysHQ/yosys) · [nextpnr](https://github.com/YosysHQ/nextpnr) · [Trellis data](https://github.com/YosysHQ/prjtrellis-db) |
| Board programmer | openFPGALoader 1.2.0, Apache-2.0. Install separately on the machine with USB access. Windows MSYS2 UCRT64 package: `mingw-w64-ucrt-x86_64-openFPGALoader`. The public source package contains no programmer executable, DLL, cable driver or vendor tools. [Install](https://trabucayre.github.io/openFPGALoader/guide/install.html) |
| Other validation | Archived official BIO reference `7e9c9615e1c900c7ddae1c4645a87078b217abc3`. Full development proof suites also use their pinned official RTL, native Yosys and C toolchain. [BIO source](https://github.com/baochip/bio-sim) · [CI recipes](https://github.com/doraneko94/bio2rtl/tree/feat/hackathon-2026/.github/workflows) |

The Python venv below is for optional external WebAssembly tools. Native executables can be supplied via the same environment variables. The Rust CLI, project files and hardware-record reader do not invoke a Python interpreter. 下のvenvは外部FPGAツール向け。ネイティブ版も指定できる。コンパイラとレポート更新はRustで動作する。The compiler is Apache-2.0. Separately obtain the TR-1um PDK and accept its terms for SPICE models or manufacturing. [License](../LICENSE) · [TR-1um environment](https://github.com/ishi-kai/OpenEDA-PDK_SetupScript)

With Rust and Verilator installed / RustとVerilatorを用意した後に実行する。

```bash
cargo build --release --bin bio2rtl --locked
verilator --version
python3 -m venv "${TMPDIR:-/tmp}/bio2rtl-fpga-tools"
source "${TMPDIR:-/tmp}/bio2rtl-fpga-tools/bin/activate"
pip install 'yowasp-yosys==0.71.0.0.post1285' 'yowasp-nextpnr-ecp5==0.11.1.0.post826' 'yowasp-runtime==1.96' 'wasmtime==47.0.1'
export YOSYS=yowasp-yosys NEXTPNR_ECP5=yowasp-nextpnr-ecp5 ECPPACK=yowasp-ecppack
export BIO2RTL_PROOF_YOSYS=yowasp-yosys VERILATOR=verilator
tools/reproduce_fpga.sh "$PWD/build/submission"
```

The two tracked disassemblies contain the executable bytes, so this path does not require recompiling C. The CLI decodes the bytes and writes `program.bin`. To verify an independently assembled file, pass `--firmware program.bin` to `deploy`. The script contains the individual `deploy` invocations. 追跡済みの逆アセンブルから実行可能な命令列を取得する。C再コンパイルは不要。独立したバイナリがある場合は `--firmware` で全バイトを照合できる。[Commands / コマンド](../tools/reproduce_fpga.sh)

| Under / 出力先 `build/submission` | Files / 内容 |
|---|---|
| `divider/`, `i2c/` | `program.bin`, `core.sv`, `tr1um/`, `ulx3s-85/{top.sv,pins.lpf,top.bit,stages.tsv,route.json}`, `report.json`, `report.html` |
| `divider-report/`, `i2c-report/` | Final JSON and offline HTML including board observations / 実機報告を取り込んだJSONとオフラインHTML |
| `tr1um/` within either design | TR-1um verification and Xschem products / TR-1um検証と回路図 |

For a standalone TR-1um build or a later bench report / TR-1um単独生成と追加実機報告の場合。

```bash
target/release/bio2rtl build examples/clock_divider_by4/clock_divider_by4.dis --build-dir build/tr-divider
target/release/bio2rtl build examples/i2c_gpio_2bit/i2c-gpio-hw.dis --build-dir build/tr-i2c
target/release/bio2rtl report-hardware build/submission/divider \
  --record tests/deploy/hardware/divider.json -o build/divider-observed
target/release/bio2rtl report-hardware build/submission/i2c \
  --record tests/deploy/hardware/i2c.json -o build/i2c-observed
```

Copy the appropriate record for a new bench run. Fill only actually observed values and retain the hashed reference. Record the programmer's input file SHA-256 on that run before setting `flashed_bitstream_sha256`. The command reads the deployment and writes only two files to a new directory. 実験ごとに記録をコピーし、確認した値と報告元を更新する。書込み時に照合したハッシュを入力すると、そのビット列の実機判定として表示する。

## 2. ULX3S wiring and measurement / 配線と実測

Use one design at a time. Remove power to change wiring. Identify ULX3S J1 by its square pad 1 and ground continuity at pad 4. Check the board version marking on the reverse and the U1 part. Both documented versions 3.0.8 and 3.1.8 use these pads. Check the I/O banks and the Dabao signal high level for 3.3 V before closing signal jumpers. Power the boards separately via USB and join grounds. Match voltages with a level shifter if necessary. Use a high-impedance probe for outputs. 両基板ともUSB給電、電源線は相互に接続しない。無通電で配線し、両基板の電圧を確認してから信号ジャンパを閉じる。出力同士を直結しない。[ULX3S schematics](https://github.com/emard/ulx3s) · [Dabao pins](https://baochip.github.io/dabao/pinout/)

| Signal / 信号 | Dabao physical / 物理端子 | ULX3S J1 | Connection / 接続 |
|---|---|---|---|
| GND | 33 | J1-4 | common ground / 共通GND |
| TICK or SCL | divider 34 PB4; I²C 27 PB11 | J1-6 B11 | Dabao → FPGA |
| OUT or SDA | OUT to probe only; SDA 26 PB12 | J1-8 A10 | OUT→CH2; SDA bidirectional open drain |
| RESET | external switch | J1-7 A11 | 10 kΩ to GND, momentary to local 3.3 V. High active. Divider resets without input clocks; expander needs board clock. |
| GPIO0, GPIO1 | probe / 測定器 | J1-10 A9, J1-12 B9 | use weak pulls for input tests / 入力試験は弱い抵抗で設定 |

First prepare the divider wiring with the signal jumpers open. Power ULX3S through its FTDI USB, verify the detected 85K device, then write SRAM. An openFPGALoader executable installed on Windows can be run from WSL with a `wslpath -w` bitstream argument. 初回はSRAMへ書込み、成功後にDabaoのクロック停止を確認してジャンパを閉じる。

```bash
openFPGALoader -b ulx3s --detect
sha256sum build/submission/{divider,i2c}/ulx3s-85/top.bit
openFPGALoader -b ulx3s -m build/submission/divider/ulx3s-85/top.bit
```

Use the Dabao test-clock firmware with `bio-loader --port PORT --console` (substitute the run-mode serial port). The custom console implements `test clock stop` and `test clock start`. Stop, assert/release reset, then start. Observe PB4 and OUT together. When input measures 2 Hz, expect 0.5 Hz output and 50% duty in steady state, 16 input periods per four output periods. Stop, confirm output holds, restart, then stop/reset/repeat and save the waveform. The owner's report supplies only the functional outcome. 入力実測が2 Hzなら期待値は0.5 Hz。デューティ比は測定器で複数周期を計測する。停止・保持・再開・リセットを実施した場合は各項目を記録する。

For expander testing, switch off both boards, replace divider wiring and disconnect the local BIO slave SCL/SDA jumpers. Use pull-ups to 3.3 V on SDA and SCL (typically 4.7 kΩ for short leads; check existing pull-ups and rise time). Program the expander after powering on, before connecting bus jumpers. リセット後、既存のBaoProbe検査アプリを実行する。ローカルBIOスレーブを同じバスから切り離す。USBアプリと分周検査用カスタムファームウェアは別途取得・準備する。 [BaoProbe](https://github.com/J-IMPACT/baoprobe) · [bio-loader](https://github.com/baochip/bio-loader)

```bash
openFPGALoader -b ulx3s -m build/submission/i2c/ulx3s-85/top.bit
```

On the Dabao host run `baoprobe ports`, then `bio-loader --port PORT --console`. For an existing BaoProbe test project, `baoprobe run --no-monitor` installs its application and firmware from bootloader mode and can overwrite existing Dabao firmware. Expect `id` → 0x20; `dir 0`, `out 2`, `out`, `in` → OUT/INPUT 0x02; `test` → 0,1,2,3,0. With GPIO0 weakly pulled up and GPIO1 down, `dir 3`, `in` → 0x01. Capture address 0x42, repeated START, ACK and final master NACK. The Xous master setting is 400 kHz. Measure SCL and bus rise times on the actual setup. I²C実機は未実施。書込み禁止や異アドレスの検査は、固定コマンドの操作範囲とシミュレーションを区別して記録する。

## 3. Preservation / 証跡の保存

Keep each deployment directory, observation JSON, tool versions, command exit codes and captured waveforms together. To prepare a public source archive from a local Git checkout, use `tools/package_hackathon_source.sh HEAD bio2rtl-submission-source.tar.gz`. The export is scoped to the Rust compiler and FPGA demos. Historical archives referenced by developer regression workflows remain in the development checkout. 完全な開発履歴と提出用ソース一式は保存範囲が異なる。元の証跡アーカイブを含む履歴を公開する場合は、過去のPC固有パスを別途レビューする。
