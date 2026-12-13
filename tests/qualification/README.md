# Word ranges, connected specialists and dynamic GPIO qualification

Run commands from the repository root. The initial cohort has 10 pad specifications and 11 linked images. The rotate filter uses the same reference at 4 and 48 rounds. The four later images have their own first-run record. The previous 16 images and their frozen oracle remain in [the comprehensive suite](../comprehensive/README.md).

[model.py](model.py) defines GPIO numbering, directed stimuli, simultaneous-event priority, reset, and settled DATA/OE for the initial cohort. [unseen.py](unseen.py) defines the later cohort. The oldest history bit is dropped by the BIO. The population oracle recounts the entire history. Open-drain readback resolves internal and peer low drives before sampling. The push-pull peer releases during output. A sample row is a transaction, with publication of the preceding result at the next sample boundary. File and trace digests and the official post-link checks are in [manifest.json](manifest.json) and [unseen.json](unseen.json).

## Build and assemble

The ordinary report needs the Rust executable and its bundled parts database. The qualification commands below use the development dependencies listed in [the previous suite](../comprehensive/README.md) and [the official timing workflow](../../docs/shared-timing/README.md). For physical-clock proof use the pinned official CPU checkout and projection, a native Yosys SAT build, Z3, and a Yosys-compatible ABC on PATH. For FPGA use the ECP5 toolchain. Real Xschem export also requires the TR-1um PDK and symbols specified in the root README.

```sh
cargo build --release --locked --bins --examples
cli=$(realpath "${CARGO_TARGET_DIR:-target}/release/bio2rtl")
: "${BIO_SIM:?Set BIO_SIM to the official bio-sim checkout}"
export BIO2RTL_PROOF_YOSYS=$(command -v yosys)
q=$(realpath -m build/reproduce-qualification)
mkdir -p "$q"
python3 tests/qualification/freeze.py "$BIO_SIM" "$q/images"
python3 tests/qualification/unseen.py "$BIO_SIM" "$q/holdout-images"
diff tests/qualification/manifest.json "$q/images/manifest.json"
diff tests/qualification/unseen.json "$q/holdout-images/manifest.json"
cmp tests/qualification/listings/rolling_population_9.bin "$q/images/listings/rolling_population_9.bin"
```

## Run, inspect and prove

```sh
"$cli" spec tests/qualification/listings/reload_timer_6bit.dis --emit-models -o "$q/one/reload_timer_6bit/spec"
python3 tests/qualification/pins.py "$q/one/reload_timer_6bit/spec/report.json" "$q/numbered"
python3 tests/qualification/test_checks.py
python3 tests/qualification/assess.py "$cli" "$BIO_SIM/build/bio_sim" "$q/final"
python3 tests/qualification/assess.py "$cli" "$BIO_SIM/build/bio_sim" "$q/hold-final" --unseen
old_images=$(python3 -c 'import json; from pathlib import Path; p=Path("tests/comprehensive"); print(" ".join([*json.load(open(p/"manifest.json")), *json.load(open(p/"holdout.json"))]))')
python3 tests/comprehensive/assess.py "$cli" "$BIO_SIM/build/bio_sim" "$q/old-final" $old_images
python3 tests/qualification/shipping.py "$cli" "$q" "$q/ship"
python3 tests/qualification/check_release.py "$cli" "$q" "$q/compiled-release"
python3 tests/qualification/storage.py "$cli" "$q" "$q/storage-final"
python3 tests/qualification/drawings.py "$(dirname "$cli")/bio2rtl-rs" "$q/schematics" "$q/ship"
python3 tests/qualification/alarm_apb.py "$BIO_SIM/build/bio_sim" "$q/official-sweep"
```

The FPGA board adapter uses eight onboard LEDs as output sites when header capacity is insufficient. Only boards that produced a bitstream and met the 25 MHz constraint qualify. The portable sample test checks two fixed seeds. Pin models take the published DIP pin numbers and apply reset, stability and edge separation before comparing settled values. The alarm APB batches retain the preceding serial transfer and compare the overlap with the continuous oracle at the original Q=512. The timeout of the single continuous trial remains in the record.

To reproduce the historical first runs, build the compiler and proof executables from the baseline commit in an independent directory and pass their absolute paths to the same drivers. Keep the output directories distinct.

```sh
"$(dirname "$cli")/examples/prove-counter-projection" "$BIO_SIM" "$q/projection" --yosys "$BIO2RTL_PROOF_YOSYS"
python3 tests/qualification/targets.py shared "$cli" "$BIO_SIM" "$q/projection" "$q/final" "$q/shared" dual_rotate_filter dual_rotate_filter_long
python3 tests/qualification/filter_proof.py "$cli" "$BIO_SIM" "$q/projection" tests/qualification/listings/dual_rotate_filter.dis "$q/final/dual_rotate_filter" "$q/proof-short"
"$cli" deploy tests/qualification/listings/dual_rotate_filter.dis -c "$q/proof-short/project.toml" --timing-evidence "$q/proof-short/official" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$q/timed-portable"
for name in dual_rotate_filter dual_rotate_filter_long; do
    "$cli" build "tests/qualification/listings/$name.dis" -c "$q/shared/$name/project.toml" --build-dir "$q/sample-shared/$name/asic"
done
python3 tests/qualification/drawings.py "$(dirname "$cli")/bio2rtl-rs" "$q/schematics" "$q/sample-shared"
python3 tests/qualification/faults.py "$cli" "$BIO_SIM" "$q/final" "$q/faults"
python3 tests/qualification/resource_mutants.py "$q" "$q/resource-mutants"
```

The stage records contain wall time and GNU time maximum RSS in KiB. A killed wrapper may record only the parent's RSS. Proofs with other images, clocks, or a different startup contract cannot substitute for these proof results. Open a design ZIP's `spec/report.html` locally. The offline schematic and pad-verification commands are also described in [the comprehensive suite](../comprehensive/README.md).

For the full filter shared datapath, use `filter_proof.py` with the long listing, its own assessed directory and Q=16,384. For an isolated Xschem profile after `drawings.py`, the three arguments are the mapped ASIC directory, the verifier's routed working directory and a new output directory. For example:

```sh
python3 tests/qualification/profile_xschem.py "$q/sample-shared/dual_rotate_filter_long/asic" "$q/schematics/sample-shared/dual_rotate_filter_long" "$q/profile-final/dual_rotate_filter_long"
```

The profile loads the full labelled view without a display, enumerates its nets, exports top-only and hierarchical SPICE and checks the hierarchical file against mapped SPICE. The two exports reuse the loaded circuit. Their timing includes disk output.
