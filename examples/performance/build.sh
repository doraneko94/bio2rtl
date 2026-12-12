#!/usr/bin/env bash
# Produce official instruction evidence and certify the same portable and TR-1um core.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
name=$1
style=$2
out=$(realpath -m "$3")
projection=$(realpath "$4")
observer=$(realpath "$5")
dir="$here/$name"
listing="$dir/$style.dis"
mkdir -p "$out"
sed "s/program=\"program.dis\"/program=\"$style.dis\"/" "$dir/project.toml" > "$out/project.toml"
"$BIO2RTL" build "$listing" -c "$out/project.toml" --build-dir "$out/mapped"
bash tests/timing/prepare_snapped.sh "$listing" "$out/mapped" 512 "$BIO_SIM" "$projection" "$BIO2RTL" "$out/evidence"
"$BIO2RTL" deploy "$listing" -c "$out/project.toml" --timing-evidence "$out/evidence" --formal-yosys "$BIO2RTL_PROOF_YOSYS" -o "$out/deployment"
python3 - "$dir/vectors.json" "$out" <<'PY'
import json,sys
from pathlib import Path
p=Path(sys.argv[2]);v=json.load(open(sys.argv[1]));(p/'stimulus.json').write_text(json.dumps(dict(input=v['input'])))
PY
"$observer" "$out/evidence/cpu/imem.bin" "$out/deployment/tr1um/sampled_proof.json" "$out/stimulus.json" "$out/trace.json" 512 0
python3 "$here/trace.py" "$dir/vectors.json" "$out"
