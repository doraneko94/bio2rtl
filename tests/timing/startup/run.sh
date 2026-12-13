#!/usr/bin/env bash
# One frozen input, fresh local build, stock APB simulation and cutpoint proof.
set -euo pipefail
if [[ $# != 5 ]]; then
    echo 'usage: bash tests/timing/startup/run.sh LISTING PERIOD OUTPUT CPU_PROJECTION OBSERVER' >&2
    exit 2
fi
listing=$(realpath "$1")
period=$2
out=$(realpath -m "$3")
projection=$(realpath "$4")
observer=$(realpath "$5")
: "${BIO2RTL:?release bio2rtl executable}" "${BIO_SIM:?pinned upstream checkout}" "${BIO2RTL_PROOF_YOSYS:?Yosys executable}"
python3 tests/spec/io-time/fixture.py "$listing" "$out" --period "$period" --divider-restart
"$BIO2RTL" build "$listing" -c "$out/project.toml" --build-dir "$out/mapped"
bash tests/timing/prepare_snapped.sh "$listing" "$out/mapped" "$period" "$BIO_SIM" "$projection" "$BIO2RTL" "$out/evidence"
"$BIO2RTL" deploy "$listing" -c "$out/project.toml" --timing-evidence "$out/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$out/deployment"
python3 tests/timing/startup/replay.py "$observer" "$out/evidence/cpu/imem.bin" "$out/deployment" "$out/vectors.json" "$out/replay"
