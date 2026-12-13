#!/usr/bin/env bash
# Reproduce one whole composition from a listing and the pinned CPU elaboration.
set -euo pipefail
if [[ $# != 7 ]]; then
    echo "usage: bash run.sh CLI CPU_PROJECTION BIO_SIM LISTING PROJECT NEW_DIRECTORY PROOF_YOSYS" >&2
    exit 2
fi
cli=$(realpath "$1")
projection=$(realpath "$2")
sim=$(realpath "$3")
listing=$(realpath "$4")
project=$(realpath "$5")
out=$(realpath -m "$6")
export BIO2RTL_PROOF_YOSYS
BIO2RTL_PROOF_YOSYS=$(realpath "$7")
mkdir -p "$out"
"$cli" build "$listing" -c "$project" --build-dir "$out/mapped"
period=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["period_clocks"])' "$out/mapped/sampled_proof.json")
bash "$(dirname "$0")/../prepare_snapped.sh" "$listing" "$out/mapped" "$period" "$sim" "$projection" "$cli" "$out/evidence"
"$cli" deploy "$listing" -c "$project" --timing-evidence "$out/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$out/deploy"
