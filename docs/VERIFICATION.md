# Verification status

## Baochip Hackathon 2026

Both demos ran on all three hardware configurations. After testing the BIO, we stopped it and moved the same external LEDs to the ULX3S and then to the discrete ICs. Dabao’s main CPU supplied the test signals throughout.

| Demo | Dabao BIO | ULX3S | Discrete ICs | What we checked |
|---|---|---|---|---|
| [Counter with capture](../README.md#demo-fpga) | Verified | Verified | Verified, 3 ICs | COUNT changes the internal count. CAPTURE updates the LEDs. RESET clears the count and display. |
| [Serial PDM](../examples/serial_pdm_8bit/README_en.md) | Verified | Verified | Verified, 5 ICs | Changing the serial input changes LED brightness. Setting the level to zero switches the LED off. |

[Counter demo video](https://www.youtube.com/watch?v=G8dgRv0rvxQ) · [Wiring and test sequences](practical/replacement-demo.md) · [Digital checks](practical/fpga-ports.json)

The owner used the README C builds (98 bytes for Counter and 116 bytes for Serial PDM). The bundled assembly images (160 and 172 bytes) passed the recorded digital comparisons. The offline CLI associates an observation with the decoded image SHA-256, the parts and numbered IC wiring and any supplied FPGA port and clock contract. The recorded hashes identify reference builds. The hardware checks cover the behavior above. The [report and RTL checks](report-design/corrections/README.md) and [Dabao transfer tests](practical/preflight.md) document separate software tests.

## Earlier releases

The regression tables below refer to the v1.2.1 release and its original examples.

## Executable inputs

The public compiler checks 16- and 32-bit machine words against typed registers, immediates, memory offsets and control targets before lowering. ABI names, BIO names and supported instruction aliases may describe the same encoding. The official build links the program independently and checks its binary against the decoded listing. Historical mnemonic fixtures use the separate Cargo regression example. The original five inputs and all pin counterexamples are available for replay. Run `bash tools/check_historical_listings.sh` before comparing the historical artifacts. [Executable input hashes and measurements](baseline/executable-inputs.json) · [C toolchain and archived listings](../examples/BIO_SIM_SOURCES.md)

## Python baseline for the Rust migration

Run `make release-regression` followed by `make compare-python-outputs`. The latter compares the exported circuits, I/O bindings, mapping proofs and signal results with the fixed Python build from `dfd4404`, and checks TR-1um cell counts and areas including physical support. The original BIO pin comparison has its own baseline and manual workflow.

The installed Rust executable passed the final comparison for the five shipped inputs and the five disassemblies rebuilt from C. Both the core and the full-chip cell counts and areas matched Python for every input. The C-derived I²C circuit uses different expressions for one control function. Its next state matched the Python result on all 6,144 reachable control transitions. The comparison record includes these file differences, the input hashes, and the measured time and peak memory per input. [Fixed Python measurements](baseline/python-dfd4404.json) · [Final Rust comparison](baseline/rust-stage1-final.json)

The optional `bio2rtl production` pipeline maps emitted SystemVerilog to TR-1um and checks every flip-flop's next value, clock, reset and asynchronous control, all 64 GPIO output and direction bits, net drivers and combinational cycles. All 48 stages use the Rust executable. Run the archive replay with `cargo run --locked --example compare-mapped -- build/historical-regression --python-all --signal-traces build/historical-traces --storage-passes target/release/bio2rtl-rs`. It includes both encodings of the archived full-width I²C design and seven deliberately damaged netlists.

## Independent BIO comparison

All five programs have pin-level counterexamples against the official BIO RTL. For example, with four 1 µs input pulses and a 1 MHz BIO clock, `set_after_3_rises` ends with GPIO18 low on the BIO and high on its generated circuit. The test executes the machine code built from the example C source and feeds the same timed pin waveform to the mapped Verilog. The overall equivalence verdict for each program is **FAIL**. The mapping and structural checks below retain their original scope. [Measurements and replay instructions](PROGRESS.md#公式bioの実行と専用回路の端子比較)

## Bundled example builds

The five bundled `.dis` examples complete configuration checking, semantic compilation, TR-1um mapping, Xschem generation, and the final project verifier.

| Example | Cells | DFFR | Mapped cell area |
|---|---:|---:|---:|
| `set_after_3_rises` | 16 | 3 | 51,870.36 µm² |
| `clock_divider_by4_75pct` | 11 | 3 | 40,351.96 µm² |
| `serial_pattern_1101` | 29 | 7 | 95,521.34 µm² |
| `clock_divider_by4` | 12 | 3 | 42,862.22 µm² |
| `i2c_gpio_2bit` | 122 | 21 | 422,625.12 µm² |

All five final CLI manifests report `bio2rtl_version = 1.2.1`.

## Mapped-signal regression

`bio2rtl check-example-signals --build-root build/release_regression` evaluates the generated standard-cell netlists for the four simple examples. The observed post-edge output sequences match the expected sequences:

- `set_after_3_rises`: `0 0 1 1 1 1 1 1`
- `clock_divider_by4`: `1 0 0 1 1 0 0 1`
- `clock_divider_by4_75pct`: `0 1 1 1 0 1 1 1`
- `serial_pattern_1101`: `1 1 0 1 1 1 1 1`

The output pin in these four builds is inferred as a readback-free push-pull output and uses `gpio_o`.

## I2C regression

The `i2c_gpio_2bit` build has:

- 122 standard cells
- 21 DFFR plus the S00 non-DFF NOR-latch state
- 422,625.12 µm² mapped standard-cell area
- mapping mode `global_semantic_neutral_dag`
- legal-product canonical elimination: 4,968 states / 9,700 stored unique edges
- global semantic mapping proof: **98,056 truth checks, PASS**
- selected physical mapping proof: **98,056 truth checks, PASS**

The v1.2.0 documentation previously stated 163,592 checks. The mapper and proof implementation in the original v1.2.0 source snapshot is unchanged in v1.2.1; rerunning that implementation for the 122-cell snapshot produces `truth_checks = 98,056` in both final proof JSON files. v1.2.1 corrects the documentation to match the generated artifacts.

The inferred external I/O support is:

- SCL: `direct`
- SDA: `sda_io`
- GPIO0: `gpio_io`
- GPIO1: `gpio_io`

The directed I2C regression checks and passes:

- address ACK
- GPIO output write; final `(OE18, OE19, OUT18, OUT19) = (1, 1, 1, 0)`
- GPIO input/read path
- repeated START read sequence
- first read byte `0x01`
- second read byte `0xFF`
- master NACK after the second byte
- wrong address `0x86` returns NACK
- final global and selected mapping proofs

## Canonical routed Xschem core

For the 122-cell I2C core, `routed_xschem_export_audit.json` reports:

- 9 placement rows
- 10-unit coordinate grid
- 122 cells
- 2,087 wire segments
- internal `lab_pin` count = 0
- off-grid coordinates = 0
- zero-length wires = 0
- floating/ambiguous terminals = 0
- cell overlaps = 0
- foreign-net wire / unrelated-pin clearance violations = 0
- different-net parallel-wire spacing violations = 0
- internal vertical segments spanning two or more rows = 0

Six unused DFFR output pins are explicitly emitted as `noconn`; they are listed in the audit and are not floating or ambiguous routed terminals.

The release generator emits only the canonical `*_core.sch` / `*_core.sym` core view. `*_manual.sch`, `*_core_phy.sch`, and `*_core_phy.sym` are not generated.

## Core-only regression

`set_after_3_rises` is also built without `[physical_support]`.

The core-only build:

- completes with 16 cells / 3 DFFR / 51,870.36 µm²
- does not emit `*_fullchip.sch`
- does not emit `physical_support_inferred.json`
- does not require the physical-support recipe path for core mapping

The following support-enabled and core-only artifacts are byte-for-byte identical:

- `set_after_3_rises.structural.v`
- `physical_dhir_v18_stage7.json`
- `xschem/set_after_3_rises_core.sch`

This checks the v1.2.1 separation between TR-1um core mapping and optional physical support.

## Other release checks

The release snapshot also passes:

- `bio2rtl check` for all five bundled examples
- Python `compileall` for `bio2rtl`, `semantic_frontend`, and `tools`
- generic pass-manager optionality regression
- semantic dead-cone regression
- `gpio_o` recipe/hash, support-selection, no-readback, and drive/Hi-Z regression
- editable package build/install with version `1.2.1`

The Rust release regression runs the GPIO, pass-manager, dead-cone and minimum-cover tests, then checks the generated circuits and signals. Python package installation and bytecode compilation are checked separately in CI. Run the native tests from the checkout.

```bash
make release-regression
```

## External toolchain and analog checks

`make release-regression` starts from the `.dis` files included in this repository. Regenerating those files from the bundled C sources is a separate check because it depends on the external Baochip `bio-sim`, `ziglang`, and RISC-V `objdump` toolchain. In the documented OpenSUSI-TR10 WSL environment, run:

```bash
cargo run --release --locked --bin bio2rtl -- run-bio-sim-example ../bio-sim --all
cargo run --release --locked --bin bio2rtl -- check-example-signals --build-root build/bio_sim_demo
```

The generated electrical benchmark and physical-support schematics are digital/static release artifacts. Transistor-level timing, analog rise/fall behavior, POR startup, and bus-frequency margin require Xschem/ngspice with the installed TR-1um PDK and are not claimed by the digital release regression.

### Independent event verification

`bio2rtl analyze-timing PROGRAM.dis -c CONFIG.toml` returns the control-flow graph, GPIO read/write sites, possible distances to the next read in retired instructions, and special-register dependencies. Normal builds write `circuit_specification.md` and `circuit_specification.json` in the build root. The `[timing]` table accepts `bio_clock_hz`, `gpio_sync_bypass_mask`, `quantum_divider_raw`, `output_max_delay_ps`, `tolerance_ps` and per-pin `[timing.inputs.PIN]` windows in picoseconds. Supplying a value records a requirement; the independent checker reports precisely the settings and input grid it actually used.

For single-input rising-edge contracts, build the checkpoint bridge against pinned bio-sim and run the Rust verifier on the **C-generated binary, matching disassembly and exported structural Verilog**. The full invocation for the first two projects is:

```sh
bash tools/bio_reference/build_state_bridge.sh path/to/bio-sim build/bio-state-oracle
bash tools/bio_reference/check_event_suite.sh build/bio-state-oracle/bio-state-bridge path/to/bio-sim/sw build/bio_sim_demo
```

A contract gives the observed and driven pin masks, initial data, the output sequence on rising edges, the first index of its repeating suffix, and the minimum high/low durations in half-clocks. The checker explores every reachable point at which the next transition is allowed. Recurrence at a constant level establishes indefinite retention. It checks direction and the entire sequence of driven values during every half-clock interval. The bridge saves the whole digital state plus the external clock-divider phase. The initial Low prefix includes the true running cycle counter. Thereafter the only projected field is core 0's free-running counter. Both RTL mux selectors must exclude x31 before and after every half-clock or the verifier stops. The pinned RTL, its dual-port core configuration and the clock driver are dependencies of this argument.

On the circuit side the verifier checks that the structural Verilog exactly matches the physical cell inventory, runs that Verilog with the functional TR-1um models, observes pad changes at every scheduled timestamp until delayed effects have settled, and closes a recurrence over all cell pins and the expected phase. The current mapped checker accepts separate input/output pads and DEL4 driven by primary inputs. Minimum dwell exceeds the cell-model settling horizon. The DEL4 model's 1 ns delay is a simulation parameter. The checker makes no guarantee on silicon propagation delay or setup/hold.

The JSON and Markdown reports distinguish the complete result including startup from the post-initialization event property. Exit status 1 preserves a counterexample, even if the steady-state property passes. Exit status 2 signals an input or verifier error. The separate unrestricted cycle comparison and its stored counterexamples still apply.

### Fixed-Quantum PWM

The public build command accepts a core-only single-output `timing-equivalent` profile. A real firmware image is reconstructed from the listing. The supported autonomous RV32I subset consists of constant and register operations using ADDI/LUI/SLLI, unconditional jumps, Quantum waits and GPIO writes. The profile prohibits explicit external service accesses. The official RTL still executes phantom FIFO/Quantum accesses under the specified host and FIFO reset conditions. The time reference is 1 MHz, the core-0 integer divider is fixed and both pad data and drive enable are snapped to Quantum. The project explicitly requests retention of the BIO startup phase. The reset input restores the state at the end of the specified boot sequence. Synthesis uses the program's reachable digital state orbit. An independent period, width and startup contract must pass before mapping.

The compiler emits a dedicated phase counter and registered data/enable signals. If the first enable and High occur in the first output period, the enable register also records initialization and the counter can wrap at the PWM period. The verifier compiles the exported structural Verilog and checks driven data and enable against the reference at both halves of each clock through recurrence. Equality of all mapped registers at the loop boundary closes the induction. The core Xschem routing and instance count are checked separately. The guarantee applies to the declared single boot, idle host and autonomous program. A request for unrestricted cycle-equivalent operation still requires a separate backend.

With the checkpoint bridge already built and Verilator on PATH:

```sh
export BIO2RTL_STATE_BRIDGE="$PWD/build/bio-state-oracle/bio-state-bridge"
bash tests/timing/fixed_pwm/check.sh "$PWD/target/release/bio2rtl" build/quantum-pwm
```

The script assembles the programs, runs the ordinary build, tests an incorrect time specification, and checks that inverted mapped output is detected. Positive builds include the replayable reference sequence, structural testbench, independent proof and human/machine circuit specifications. [PWM project settings](../tests/timing/fixed_pwm/bio2rtl.toml)

For the timed profile the bridge permits a transient x31 selector outside operand capture. In the pinned dual-port PicoRV32 the register mux outputs can enter synchronous core state only in LD_RS1/LD_RS2. A selector for x31 in either capture state terminates the proof. The event verifier retains its stricter selector check at every half-clock.

### GPIO read intervals in clock cycles

`bio2rtl analyze-sampling --bridge BRIDGE --dis PROGRAM.dis --firmware PROGRAM.bin --input-gpio 16 --sync-bypass-mask 0 --report reads.json` runs the exhaustive analysis on one executable. The optional `--baseline` checks saved intervals. The regression command `bash tools/bio_reference/check_sampling.sh BRIDGE BIO_SIM_SW` runs the original C divider and three-pulse counter with both GPIO16 synchronizer settings. The clock frequency is 1 MHz. Starting at APB start completion, either GPIO16 level is possible at every half-clock with no dwell restriction. The host remains idle and driven outputs feed back to the pads. The checker observes the actual register-file address and read enables immediately before a rising edge of core 0's gated clock. The report gives the instruction address and the earliest and latest possible next read. A separate flag identifies reachable executions that stop reading indefinitely. Legal input detection widths also depend on the synchronizer, signal phase and subsequent program behavior.

The proof explores both input values from every reachable official RTL checkpoint. It computes distances on the graph of transitions up to the next read. A cycle can delay a later read without bound only if a read remains reachable from the cycle. Lossless compression of complete serialized checkpoints reduces memory use. The first 256 half-clocks retain the exact hardware clock counter. After that the verifier checks both operand selectors before and after every step before projecting it out. [Saved sampling bounds and resource measurements](baseline/bio-gpio-sampling.json)

## Clocked GPIO from cold power-on

The cycle GPIO backend accepts a closed single-core RV32IC GPIO program with one variable input and one observed output. The independent reference is the pinned BIO RTL. Its host performs reset, loads the executable through APB, selects the GPIO synchronizer and starts core 0. All later host ports stay idle. GPIO levels may change before either edge from power-on, and chip reset may change before either edge after the last host transaction. Output observation includes every pad's drive enable and its value whenever driven. The reference checks APB readiness on each boot transaction for every input branch. [Test contract](TIMING_TESTS.md) · [Upstream host driver](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/sim/sim_main.cpp)

The checker explores both input levels during boot and all four input/reset combinations afterwards. Equal checkpoint pages are stored once, with byte equality checked on lookup. At operand capture the GPIO cycle checker rejects any x31 selection that can transfer the core clock count. The pinned LUI/AUIPC/JAL decoder takes both operands from the PC, zero or immediate fields. Immediate ALU and shift instructions take operand 2 from an immediate field. The checker can keep the count projected in those positions while allowing all GPIO, FIFO and Quantum side effects of the official RTL. Once the host is idle, all four clock gates have closed, enables and queued restarts are zero and pin inversion and snapping are disabled, disabled cores can no longer advance. Their frozen writeback selections and values, asynchronous GPIO masks, aggregator registers, current pads, clock and reset determine all future pad values. A writeback frozen while changing GPIO direction still participates after release. The checker retains these fields and checks closure of this condition on every successor from a stopped representative. [Clock gates](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/lib/icg.v) · [BIO GPIO and reset logic](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/bio_bdma.sv)

Rust refines the reachable relation until each class has one observation and one destination class per input. It checks this property for every original transition, then maps the resulting machine to flip-flops and shared logic. The independent structural check compiles the exported Verilog with functional TR-1um cells. It closes the reachable product of reference class, clock phase, input levels and **all** mapped storage. Each edge checks the pads both after applying inputs and after toggling the clock. The input contract uses stable two-state levels on the half-clock grid. Physical pulse widths, setup and hold, metastability and propagation delay require separate characterization.

```sh
export BIO2RTL_STATE_BRIDGE="$PWD/build/bio-state-oracle/bio-state-bridge"
bash tests/timing/cycle_counter/check.sh target/release/bio2rtl build/official-bio-sim/sw build/cycle-gpio
bash tests/timing/cycle_divider/check.sh target/release/bio2rtl build/official-bio-sim/sw build/cycle-gpio
bash tests/timing/cycle_divider/counter_guard.sh "$BIO2RTL_STATE_BRIDGE" build/cycle-gpio/counter-operand
cargo run --locked --example compare-mapped -- build/cycle-gpio --timing-baseline docs/baseline/bio-cycle-gpio-timer.json
cargo run --locked --example compare-mapped -- build/cycle-gpio --timing-baseline docs/baseline/bio-cycle-gpio-order.json
```

For a run of input-independent High-Z states at power-on, the Rust mapper also builds a one-shot binary counter and a separate machine for the remaining states. It considers this split only when no transition from the remaining states returns to the prefix. Complementary flip-flop outputs encode the initial offset. Overflow releases the body on the specified edge and stops further counter updates. The structural verifier includes the timer and the body in its storage comparison. The proof report gives each mapping's cell count and area and identifies the selected implementation. The timer, falling-edge sampling, shared state/logic and GPIO output registers are itemized separately. A physical implementation must check the boot-complete net's reset recovery and removal timing.

The 4-divider fixture uses the complete executable rebuilt from C under the same cold-boot contract and the default two-stage synchronizer. An additional direct test reads x31 as an actual ALU operand and requires rejection of the clock-counter projection. The cycle reports retain the reference/mapped transition counts and measured costs alongside the executable hashes. [4-divider contract](../tests/timing/cycle_divider/bio2rtl.toml)

Each clocked GPIO fixture also replays 12 finite input/reset histories on an uninterrupted instance of the official RTL. Its actual APB transactor performs all boot operations while inputs vary. This checker compares pads before input changes and at clock boundaries and uses neither saved checkpoints nor a projected clock counter. These runs cross-check the reference extraction. The exhaustive product establishes unbounded equivalence against the projected checkpoint model. The full-chip projection still has outstanding formal obligations. [Initial direct mapping](baseline/bio-cycle-gpio.json) · [Boot timer measurements](baseline/bio-cycle-gpio-timer.json) · [Current counter and divider measurements](baseline/bio-cycle-gpio-order.json)

### Consecutive-sample GPIO filter

The host resets, loads, sets an integer Quantum divider, enables input and output snap to core 0 and starts that core with the other external inputs held at zero. Verification starts at completion of the APB start. The designated input can subsequently change before any rising or falling edge. The host stays idle. The dedicated reset re-establishes the post-start initial state.

The reference explores both input levels at every half-clock until the official state graph closes. It records all pad enables, driven values and the official divider enable. On a rising edge that enables sampling, the two-stage input path uses the pin from two rising edges earlier. Startup has its own measured boundary sequence. The Rust checker compares the complete graph to a monitor that counts consecutive samples differing from the most recently accepted level. It verifies when the output becomes enabled and checks every subsequent output boundary. In particular, pulses at N consecutive sample instants count even when the pin returns Low between them. [Official GPIO and divider connections](https://github.com/baochip/bio-sim/blob/7e9c9615e1c900c7ddae1c4645a87078b217abc3/rtl/bio_bdma.sv)

The mapper evaluates a shift register and a binary counter sized for the maximum pending count. The structural check compares the exported Verilog, including every mapped flip-flop, against the official pad relation. An additional continuous simulation replays twelve finite input histories without checkpoint restoration. The test also changes the required number of samples, inverts the data output and bypasses one input synchronizer stage in separate copies of the netlist. Each error must yield a counterexample. [Test contracts](TIMING_TESTS.md) · [TR-1um baselines](baseline/quantum-noise-filter.json)

```sh
export BIO2RTL_STATE_BRIDGE="$PWD/build/bio-state-oracle/bio-state-bridge"
bash tests/timing/noise_filter/check.sh target/release/bio2rtl build/quantum-noise-filter
cargo run --locked --example compare-mapped -- build/quantum-noise-filter --timing-baseline docs/baseline/quantum-noise-filter.json
```

## Checkpoint projections and proof strength

Run `cargo run --locked --example prove-counter-projection -- /path/to/bio-sim build/counter-projection --yosys yosys` to check the counter guard on the pinned BIO register file and CPU. The Rust driver checks the RTL hashes, removes synthesis-only case directives, elaborates the official parameters, exposes the flip-flops, then rejects any remaining sequential or unknown primitives. Both instances receive the same arbitrary register values and inputs except the two independently chosen 30-bit clock counts. The solver checks every exposed flop input, clock, reset and output under the expression also compiled into the Verilated checkpoint bridge. The two SAT witnesses establish that the guard admits different count values and that dropping the guard can change behavior. The formal circuit is the proof reference only. [Guard and proof driver](../tools/bio_reference/counter_projection/main.rs) · [Pinned result and witnesses](baseline/counter-projection.json)

Run `bash tools/bio_reference/raw_gpio/check.sh /path/to/bio-sim build/raw-gpio` with Verilator 5.020 to check the raw-input projection. The Rust checker inspects the fully elaborated top, including every reference to its raw inputs and interface pins. The raw bus drives the D input of the first 32-bit synchronizer. Reset, GPIO output data, drive enables and other storage have no additional path from the raw input. Between sampling edges, a temporary value on that input cannot change retained digital state. The bridge supplies the next actual external input before advancing the clock. The test elaborates three faulty RTL designs separately, adding an output bypass, a second raw capture, and falling-edge sampling. [Structural checker](../tools/bio_reference/raw_gpio/main.rs) · [Results and resources](baseline/raw-gpio-projection.json)

Clocked GPIO builds independently check the quotient map from every reachable projected checkpoint to a class. They verify the initial class, clock phase, drive enable, driven value, every labeled successor, coverage of both graphs, and an admissible indefinitely repeatable input history. Read the `quotient_check` and `stage_seconds` sections of `clocked_pad_proof.json`. The four transition slots include duplicate slots for unavailable runtime reset choices during boot and for sampled filters. The count of actual RTL transitions is recorded separately. The stopped-core abstraction, replay of host state, and their composition with the other projections still have open proof obligations for the complete chip. Earlier recorded unbounded results hold on the projected reference. The direct oracle waveform tests have a finite duration.

## 実行可能な広幅データ処理の検査

`bio2rtl analyze-updates <listing> --entry <symbol> --exit <symbol> --live 3,4 --output <dir> --yosys <executable>` は、指定した2命令境界の間で全経路の汎用レジスタ更新を取り出す。境界はリンクしたシンボル名か16進アドレス。始点を実行し、終点に達した時点の生存レジスタの全32ビットを検査する。循環やI/O・メモリ副作用を含む区間はエラーにする。条件分岐は共有したビットベクトル式で合流する。`updates.json` に入力依存関係と状態変数の分割、`mapped.v` にTR-1um回路、`mapping.json` にセルごとの面積集計と組合せSATの対象ハッシュが入る。

`--initial-entry _start --initial-exit boot_io` を同時に指定すると、初期状態から任意回数の更新で保たれるビットを求め、`inductive/` に小型化した回路を出す。独立したSAT検査で初期化・保存・全結果ビットの一致を確認する。非状態の入力語は各更新で任意。GPIO上でいつこの更新が発生するかの検証は別途必要である。

```sh
bash tests/wide/check.sh build/bio-oracle/bio-pin-trace build/wide
bash tests/wide/prove.sh target/release/bio2rtl /absolute/path/to/yosys build/wide
cargo run --locked --example compare-mapped -- build/wide --word-baseline docs/baseline/wide-datapaths.json
```

GNU RISC-V binutilsで同じソースから5本を個別にリンクする。公式RTLで308取引の端子値と駆動許可を検査する。SATでは固定した数式仕様とマップ済みの初期化、更新、バイト選択を比較し、故意に演算や桁上がりを壊した場合の反例を要求する。初期値からすべてのデータ値に到達するまで列挙する処理はない。資源測定は各出力先のTSVに実時間（秒）、ピークRSS（KiB）、終了コードの順に記録する。[事前の試験仕様](../tests/wide/CONTRACT.md)・[回路規模の基準と各段の測定値](baseline/wide-datapaths.json)

`--registered` を初期化区間と併用すると、`inductive/registered/mapped.v` に状態を保持できるTR-1um部分回路も出力する。`commit` は呼出し側が渡す論理的な更新イベントで、立上がり時の `initialize` が初期化を選ぶ。GPIO端子からこのイベントを取り出す部分は別途検証が必要。SATでは実際のDFFRセルモデルと制限前の更新式を読み、互いに無関係な初期状態からの初期化、全状態語が一致するときの次の1更新を別々に証明する。この2条件から任意回数の更新での一致が従う。試験では独立に書いた数式との比較およびフリップフロップのD端子を切断した回路の反例も要求する。[順序回路の検証仕様](../tests/wide/registered.v)

## 起動後の最小対称入力幅

`prove-bio-events --derive-common-dwell` は、従来のHigh/Low最小値が等しく、初期化後の既存契約を証明できる場合に使う。起動時のLowと全出力の仕様を固定し、以後のHighとLowの共通最小値を1半クロック刻みで探索する。各候補で射影済み公式RTLの全到達境界と任意長の保持を検査する。TR-1umモデルは1半クロック未満にすべての観測が収束することを別途確認する。最小値が1より大きい場合は直下の反例を保存し、状態復元を用いない公式RTLでも毎半クロックの全駆動許可と駆動中の値を照合する。受理される連続入力も同じ方法で再生する。最小値と応答期限はJSON、Markdown両方に出る。起動を含む判定の終了コードは従来どおりである。

```sh
bash tools/bio_reference/check_dwell.sh build/bio-state-oracle/bio-state-bridge build/official-bio-sim/sw build/bio_sim_demo
```

[事前の入力条件](../tests/timing/event_dwell.md)・[証明値・反例の入力列・独立再生の記録](baseline/bio-event-dwell.json)

圧縮命令の入力検査は `cargo run --locked --example check-compressed -- build/compressed-inputs` で再現できる。GNU objdumpで16ビットの全3象限を数値レジスタ、別名あり・なしの両方で逆アセンブルし、サポートするすべての符号でオペランドを照合する。C.SLLI/C.SRLI/C.SRAIのシフト量20は公式コアで2番目の読出しアドレスがx20になる。LUIなどの上位即値の一部が1番目の読出しアドレスx20になる場合もQuantum待ちを生じ得る。通常のイベント変換・純粋な更新式の抽出ではこれを検出する。x30による潜在的なイベント待ちはイベントマスクに依存する。単一コアの命令像にx27への書き込みがなく、リセットで0になったマスクが保たれる場合を区別する。試験は `bash tests/timing/implicit_operands/check.sh target/release/bio2rtl build/bio-state-oracle/bio-state-bridge build/implicit-operands` で実行する。

## 回路の対応段階

ここでのL2・L3の判定には、指定した参照状態からの証明と、その結果を実行可能なBIO機械語および対象回路に結び付けた記録を用いる。L4には所定の起動を含める。旧試験の判定、入力・リセットの条件、射影された参照上の証明は、リンク先で従来どおり参照できる。

| プログラムと検証契約 | L1 生成 | L2 内部 | L3 初期化後の端子 | L4 起動込み |
|---|---|---|---|---|
| 32ビットカウンタ、64ビットカウンタ、8ビットカウンタ4個、32ビットシフト、CRC-32（各4,096 B・3,840 B） | PASS | PASS | PASS | UNKNOWN |
| 同じ5機能のC別実装（GPIO・レジスタ配置変更、O2・Os） | PASS | UNKNOWN¹ | NOT_TESTED¹ | NOT_TESTED¹ |
| パルス幅計測器、可変PWM、タイムアウト付き通信（各4,096 B・3,840 B） | PASS | PASS | PASS | UNKNOWN |
| 4分周、75%波形、3パルス、1101パターン、I²Cエキスパンダ（従来イベント方式、従来起動） | PASS | UNKNOWN² | UNKNOWN² | FAIL |
| 4分周、3パルス（サイクル方式、合計3条件） | PASS | UNKNOWN² | UNKNOWN² | UNKNOWN² |
| 固定PWM（2条件）、ノイズ除去（3・4・16連続サンプル） | PASS | UNKNOWN² | UNKNOWN² | UNKNOWN² |

¹ C別実装では通常CLI、機械語からの演算と通信、マップ済み回路、308取引ずつの連続照合までを実施した。上段の10条件は別の実行ファイルに対する証明である。[C別実装の結果](baseline/wide-gpio-transactions.json)・[広幅5本の10条件](baseline/wide-initialized-levels.json)

² 従来の記録には抽象イベントモデルとの回路照合、公式参照の状態の一部を省略した任意長照合、公式RTLの有限波形検査がある。個別の証明を新しい段階に接続する際は、対象プログラムの省略状態と起動条件を検査する。既存イベント5本の起動込みFAIL、分周器・3パルスの128 µsと60・55 µsの検証値、サイクル方式のセル数は以前の契約のまま保存される。[起動時の端子比較](baseline/corrected-startup-pins.json)・[イベント入力条件](baseline/bio-event-dwell.json)・[サイクル方式](baseline/bio-cycle-gpio-order.json)・[固定PWM](baseline/quantum-pwm.json)・[フィルタ](baseline/quantum-noise-filter.json)

広幅5本は各端点で観測したREQ・ACK・全結果の順序、パルス幅計測器・可変PWM・タイムアウト回路は1 MHz基準に対する各サンプルと全出力の公開時刻を照合する。[パルス幅計測器](baseline/quantum-pulse-width.json)・[可変PWM](baseline/quantum-variable-pwm.json)・[期限付き通信](baseline/quantum-timeout.json)
