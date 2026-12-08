#!/usr/bin/env bash
# Same linked images as the 308-transaction replay and the five regional proofs.
set -euo pipefail
compiler=$(realpath "$1")
checker=$(realpath "$2")
inputs=$(realpath "$3")
out=$(realpath -m "$4")
fixture=$(dirname "$(realpath "$0")")
for name in count32 count64 count4x8 shift32 crc32; do
    mkdir -p "$out/$name"
    (
        cd "$out/$name"
        /usr/bin/time -o build.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- \
            "$compiler" build "$inputs/$name/program.dis" -c "$fixture/bio2rtl.toml" --work-dir work --build-dir published >build.log 2>&1
        /usr/bin/time -o contract.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- \
            "$checker" published "$name" --baseline "$fixture/../../docs/baseline/wide-gpio-transactions.json" --yosys "$BIO2RTL_PROOF_YOSYS" pin-contract
    )
done
# Disconnect D on a real storage bit. Require an actual SAT counterexample.
bad="$out/corrupt/gpio_transfers/handshake"
mkdir -p "$bad"
src="$out/count32/published/gpio_transfers/handshake"
cp "$src/cells.v" "$bad/"
awk '/^  DFFR / { ff=1 } ff && !done && /\.D\(/ { sub(/\.D\([^)]*\)/, ".D(1\x27b0)"); done=1 } /\);/ { ff=0 } { print } END { if (!done) exit 1 }' "$src/mapped.v" >"$bad/mapped.v"
if "$checker" "$out/corrupt" count32 --yosys "$BIO2RTL_PROOF_YOSYS" "$out/fault"; then exit 1; fi
test -s "$out/fault/counterexample.json"
