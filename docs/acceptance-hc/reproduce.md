# 再現方法

## 通常利用

**WSLのBash（通常のUbuntuで可）**　[Git、安定版Rust、Cリンカを準備](../SETUP.md#rust)します。初回はCargoが依存パッケージを取得します。部品データベースは実行ファイルに含まれます。すでに提出版を取得済みの場合は、リポジトリ直下で `cargo build` の行から実行してください。

```sh
git clone --single-branch --branch submission/hackathon-2026 https://github.com/doraneko94/bio2rtl.git
cd bio2rtl
cargo build --release --locked --bin bio2rtl
BIO2RTL="${CARGO_TARGET_DIR:-target}/release/bio2rtl"
"$BIO2RTL" spec examples/counter_capture_8bit/program.dis -o build/capture
"$BIO2RTL" spec tests/spec/acceptance/listings/contacts.dis -o build/contacts
```

各ディレクトリの `report.html` をブラウザで開く。`report.json` と `architecture.svg` も同じ実行で得られる。クリーン再生ではCargoキャッシュだけを引き継いで `cargo build --release --locked --offline` を実行し、通常CLIに `env -i PATH=/nonexistent HOME=/tmp LANG=C` を付けた。

## 新規機械語・端子照合・FPGA・ASIC

各入力のアセンブリ、対応する生成済み機械語リスティング、独立参照が [acceptance](../../tests/spec/acceptance) にある。リスティングからの通常解析は上の手順で完了する。評価入力を再リンクする場合はPython 3.10以上、GNU RISC-V binutils（`riscv64-linux-gnu-`）、upstream bio-simを使用する。公式APB実行には同リポジトリのstockシミュレータをビルドする。[公式ソースとビルド説明](https://github.com/baochip/bio-sim/tree/7e9c9615e1c900c7ddae1c4645a87078b217abc3)

```sh
git clone https://github.com/baochip/bio-sim build/bio-sim
git -C build/bio-sim checkout --detach 7e9c9615e1c900c7ddae1c4645a87078b217abc3
root=$PWD
cli="$root/target/release/bio2rtl"
suite=tests/spec/acceptance
out="$root/build/acceptance"
python3 "$suite/build.py" build/bio-sim "$out/images"
cmp "$suite/manifest.json" "$out/images/manifest.json"
python3 "$suite/screen.py" "$cli" "$out/images" "$out/final12"
python3 "$suite/screen.py" "$cli" "$out/images" "$out/reserves-final" --reserve
for src in "$suite"/listings/*.dis; do
  name=$(basename "$src" .dis)
  "$cli" spec "$src" --emit-models -o "$out/cores/$name"
done
```

生成した `sampled-circuits.sv` がメーカー非依存のRTL。追加試験で使う環境変数 `APB_SIM` にはビルド済み公式 `bio_sim` の絶対パスを設定する。Icarus Verilog、vvp、Yosys/ABC、nextpnr-ecp5、Project Trellisのecppack、GNU time、timeoutをPATHに置く。FPGAツールは `YOSYS`、`NEXTPNR_ECP5`、`ECPPACK`、論理シミュレータは `IVERILOG`、`VVP` でも指定できる。TR-1um回帰はプロジェクトのビルド環境を使用する。[既存の環境説明](../../README_ja.md)

```sh
for scope in "" "--reserve"; do
  python3 "$suite/observe.py" "$out/images" "$APB_SIM" $scope
  python3 "$suite/targets.py" "$cli" "$out/images" "$out/cores" "$out/targets" --target logic $scope
  python3 "$suite/targets.py" "$cli" "$out/images" "$out/cores" "$out/targets" --target fpga $scope
done
proof_yosys=$(command -v yosys)
python3 tests/spec/circuits/prove_architecture.py "$proof_yosys" "$out/final12/contacts" --functional
python3 tests/spec/circuits/partition.py "$proof_yosys" "$out/final12/mixer"
```

`targets/<入力>/` にテストベンチ、ULX3Sラッパー、LPF、合成・配線の結果、成功時の `top.bit`、TR-1umのマッピング結果ができる。25 MHzで入力を2段同期し、16,384クロックに1回取り込む。公開の次サンプルで結果を照合する。短パルス、異なる位相の同時イベント、再ロード時の端子波形はこの試験の範囲外。4,096バイト近傍の失敗を再生するための入力は `listings/mixer.dis`。

分割配置・汎用ゲート合成は通常CLIから利用しない。帰還演算の追加診断を再生する場合は、上で生成した `targets/mixer` を作業ディレクトリとし、次のように実行する。最初のABC9失敗と追加試験の結果をそれぞれ保存する。

```sh
cd "$out/targets/mixer"
yosys -p "read_verilog -sv $out/cores/mixer/sampled-circuits.sv board.sv; synth_ecp5 -top top -run begin:map_luts; abc -lut 4; synth_ecp5 -top top -run map_cells: -json diagnostic.json"
timeout 180 nextpnr-ecp5 --85k --package CABGA381 --speed 6 --seed 1 --freq 25 --lpf pins.lpf --json diagnostic.json --textcfg diagnostic.config --report diagnostic-route.json
cd "$root"
```

時間等価を指定した公開 `deploy` 入口の最小再現は下記。1命令の自己分岐でもコード生成前に終了コード2と `UNSUPPORTED` が返る。これは固定12入力の採点とは独立した入口の診断である。

```sh
"$cli" deploy docs/acceptance-hc/deploy-mode/program.dis -c docs/acceptance-hc/deploy-mode/project.toml -o "$out/mode-check"
```

## 既存回帰

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-features --all-targets --locked
make release-regression
python3 tests/spec/circuits/architectures.py "$cli" "$out/fixed" --prove-with "$proof_yosys"
python3 tests/spec/circuits/partition.py "$proof_yosys" "$out/fixed/filter"
python3 tests/spec/selection/evaluate.py "$out/fixed" "$out/fixed.json"
python3 tests/spec/selection/edge_parts.py "$out/fixed/divider4/report.json"
python3 tests/spec/selection/shift_parts.py "$out/fixed"
for case in divider4 i2c; do
  python3 tests/spec/circuits/reconstruction/event_datapath.py "$out/fixed/$case" "$proof_yosys"
done
BIO2RTL="$cli" sh examples/counter_capture_8bit/fpga/build.sh "$out/capture"
python3 examples/counter_capture_8bit/check.py "$out/capture" "$APB_SIM"
```

[ULX3S既存2回路の再生](../../tests/deploy/verify_reproduction.py) · [デモの機械語再生成・端子変異・実機試験](../../examples/counter_capture_8bit/README.md)
