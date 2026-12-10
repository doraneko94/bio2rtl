#!/usr/bin/env bash
# Run after check.sh so that the exact independently linked firmware is available.
set -eu
compiler=$(realpath "$1")
yosys=$(command -v "$2")
yosys=$(realpath "$yosys")
dest=$(realpath "$3")
fixture=$(dirname "$(realpath "$0")")
limited() {
    local remaining=$((1800 - SECONDS))
    if (( remaining <= 0 )); then return 124; fi
    /usr/bin/time -o "$1" -f '%e\t%M\t%x' timeout "$remaining" prlimit --as=8589934592 -- "${@:2}"
}
for name in count32 count64 count4x8 shift32 crc32; do
    SECONDS=0
    cd "$dest/$name"
    case "$name" in
        count64) live=3,4 ;;
        count4x8) live=3,4,5,6 ;;
        crc32) live=3,12 ;;
        *) live=3 ;;
    esac
    for phase in init step readout; do
        case "$phase" in
            init) start=_start end=boot_io words=$live ;;
            step) start=update end=select_byte words=$live ;;
            readout) start=select_byte end=publish words=2 ;;
        esac
        mkdir -p "$phase"
        induction=()
        if [[ $phase == step ]]; then induction=(--initial-entry _start --initial-exit boot_io --registered); fi
        limited "$phase/extraction.tsv" \
            "$compiler" analyze-updates program.dis --entry "$start" --exit "$end" --live "$words" --output "$phase" --yosys "$yosys" "${induction[@]}"
        cp "$fixture/contract.v" "$phase/contract.v"
        (
            cd "$phase"
            : > contract-netlist.sha256
            cat >contract.ys <<END
read_verilog cells.v mapped.v
read_verilog -D${name^^} -D${phase^^} contract.v
hierarchy -check -top wide_contract
proc
flatten
opt
check -assert
sat -verify -prove ok 1
sat -falsify -prove mutant_ok 1 -show-inputs -dump_json faulty-contract.json
END
            limited contract.tsv "$yosys" -Q -s contract.ys >contract.log
            if [[ $phase == step ]]; then
                sed -e "s/read_verilog -D/read_verilog -DFAULT -D/" \
                    -e '/sat -falsify/d' -e 's/sat -verify -prove ok 1/sat -falsify -prove ok 1 -show-inputs -dump_json faulty-circuit.json/' \
                    contract.ys >fault.ys
                limited fault.tsv "$yosys" -Q -s fault.ys >fault.log
            fi
            sha256sum mapped.v | cut -d' ' -f1 >contract-netlist.sha256
            if [[ $phase == step ]]; then
                cd inductive/registered
                : > contract-netlist.sha256
                cp "$fixture/registered.v" contract.v
                cat > contract.ys <<END
read_verilog ../cells.v mapped.v
read_verilog -D${name^^} contract.v
hierarchy -check -top registered_contract
proc
flatten
opt
check -assert
sat -seq 2 -set-at 1 initialize 1 -prove-skip 1 -prove ok 1 -verify
sat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify
END
                limited contract.tsv "$yosys" -Q -s contract.ys >contract.log
                # Physically disconnect D on one emitted storage cell.
                awk '/^  DFFR / { ff=1 } ff && !done && /\.D\(/ { sub(/\.D\([^)]*\)/, ".D(1\x27b0)"); done=1 } /\);/ { ff=0 } { print } END { if (!done) exit 1 }' mapped.v >faulty.v
                sed -e 's/ mapped.v/ faulty.v/' -e '/-set-at 1 initialize/d' -e 's/-verify/-falsify -show-inputs -show-outputs -dump_json faulty-storage.json/' contract.ys >fault.ys
                limited fault.tsv "$yosys" -Q -s fault.ys >fault.log
                sha256sum mapped.v | cut -d' ' -f1 >contract-netlist.sha256
            fi
        )
    done
done
