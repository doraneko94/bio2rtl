#!/usr/bin/env bash
# Join one linked image, a verified load, the digital GPIO cones and its actual
# CLI product. The pin-contract checker and CPU induction run before this step.
set -euo pipefail
checker=$(realpath "$1")
cpu=$(realpath "$2")
published=$(realpath "$3")
program=$(realpath "$4")
peripherals=$(realpath "$5")
pin_proof=$(realpath "$6")
out=$(realpath -m "$7")
yosys=$(realpath "$(command -v "$8")")
mkdir -p "$out"
echo '{"status":"INCOMPLETE"}' >"$out/result.json"
shopt -s nullglob
physical=("$published"/*.structural.v)
[[ ${#physical[@]} == 1 ]]
run() {
    "$checker" "$cpu" "$1" "$program/program.dis" "$program/program.bin" "$2" \
        --yosys "$yosys" --physical "${physical[0]}" --peripherals "$peripherals" --pin-proof "$pin_proof"
}
# Replay the compilation's control and storage obligations on these exact
# transfer bytes before issuing the joined result.
(
    cd "$published/gpio_transfers/handshake"
    for proof in prove_control mapped_induction; do
        /usr/bin/time -f '%e %M %x' -o "$out/$proof.tsv" "$yosys" -Q -s "$proof.ys" >"$out/$proof.log"
    done
)
# Deliberately suppress the decoded observable pad-change count, keeping the
# official per-instruction proofs and all input data widths intact.
if [[ ${9:-} == --check-mutation ]]; then
    wrong="$out/mutant"
    mkdir -p "$wrong/gpio_transfers/handshake"
    cp "$published/SELECTED_PHYSICAL_MAP_PROOF.json" "$wrong/"
    cp "$published/gpio_transfers/"{transfers.json,gpio_write_rules.v} "$wrong/gpio_transfers/"
    cp "$published/gpio_transfers/handshake/"{mapped.v,result.json} "$wrong/gpio_transfers/handshake/"
    sed "s/^assign changes=.*/assign changes=32'd0;/" "$published/gpio_transfers/transfers.v" >"$wrong/gpio_transfers/transfers.v"
    if run "$wrong" "$out/mutant-check"; then exit 1; fi
    grep -Fq 'proof did fail' "$out/mutant-check/proof.log"
fi
/usr/bin/time -f '%e %M %x' -o "$out/resources.tsv" "$checker" "$cpu" "$published" \
    "$program/program.dis" "$program/program.bin" "$out" --yosys "$yosys" \
    --physical "${physical[0]}" --peripherals "$peripherals" --pin-proof "$pin_proof"
bash "$(dirname "$0")/handoff.sh" "$out" "$yosys"
