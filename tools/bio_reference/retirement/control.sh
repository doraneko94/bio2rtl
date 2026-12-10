#!/usr/bin/env bash
# Close per-PC cubes over the actual synthesized CPU and a program-specific ROM.
set -euo pipefail
compiler=$(realpath "$1")
projection=$(realpath "$2")
inputs=$(realpath "$3")
dir=$(realpath -m "$4")
yosys=$(realpath "$(command -v "$5")")
checker=$(realpath "$6")
mode=${7:-local}
parking=()
check_mutants=false
if [[ "$#" -eq 9 ]]; then
    if [[ "$9" == --check-alu-mutants ]]; then check_mutants=true; else parking=("$9"); fi
fi
case "$mode" in
    local) model=control.v ;;
    registered-bus|registered-bus-zero-sim|registered-bus-imem|registered-bus-dabao|registered-bus-uniform-readback|registered-bus-sampled|registered-bus-sampled-dabao) model=registered_bus.v ;;
    *) exit 2 ;;
esac
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$dir"
cd "$dir"
printf '{"status":"INCOMPLETE"}\n' >suite.json
cp "$projection"/{core.v,regs.sv} .
sha256sum -c "$fixture/elaboration.sha256"
awk '/^proc$/{exit}{print}' "$fixture/../counter_projection/core.ys" >uncut.ys
cat >>uncut.ys <<'END'
proc
cd picorv32
expose -sep _bus_ -evert c:cpuregs
expose w:launch_next_insn w:instr_jal w:reg_pc w:cpu_state w:alu_out_0 w:is_beq_bne_blt_bge_bltu_bgeu
cd ..
hierarchy -check -top picorv32
flatten
memory
opt
write_json uncut.json
END
"$yosys" -Q -s uncut.ys >elaboration.log
check_program() {
    local n=$1 output=$2 design=$3
    mkdir -p "$output" || return 1
    (
        cd "$output" || exit 1
        printf '{"status":"INCOMPLETE"}\n' >result.json
        mkdir -p rules || exit 1
        rules=()
        if [[ "$mode" == registered-bus-sampled* ]]; then rules+=(--quantum-waits); fi
        "$compiler" analyze-retirement "${rules[@]}" "$inputs/$n/program.dis" >rules/retirement_words.json || exit 1
        bank=()
        if [[ "$mode" == registered-bus-imem || "$mode" == registered-bus-dabao || "$mode" == registered-bus-uniform-readback || "$mode" == registered-bus-sampled* ]]; then
            layout=full-bank
            if [[ "$mode" == *-dabao ]]; then layout=dabao-console; fi
            "$compiler" prepare-imem "$inputs/$n/program.dis" --firmware "$inputs/$n/program.bin" --core 0 --layout "$layout" --out imem.bin >load.json || exit 1
            bank=(imem.bin)
            if [[ "$mode" == registered-bus-uniform-readback ]]; then
                bank+=(--uniform-readback)
                parking+=(--free-reset-bus)
            fi
        fi
        "$checker" prepare "../$design" split.json "$inputs/$n/program.bin" "$inputs/$n/program.dis" rom.vh "${bank[@]}" || exit 1
        cp "$fixture/$model" control.v || exit 1
        if [[ "$mode" == registered-bus-sampled* ]]; then sed -i '1i`define SAMPLED_QUANTUM' control.v; fi
        if [[ "$mode" == registered-bus-zero-sim ]]; then sed -i '1i`define ZERO_SIM_RAM' control.v; fi
        cat >model.ys <<'END'
read_json split.json
read_verilog -sv ../regs.sv
read_verilog control.v
hierarchy -check -top control
proc
flatten
memory
async2sync
synth -top control -noabc
opt_clean
write_json scalar.json
END
        /usr/bin/time -o elaboration.tsv -f '%e %M %x' "$yosys" -Q -s model.ys >model.log || exit 1
        /usr/bin/time -o resources.tsv -f '%e %M %x' timeout 1800 prlimit --as=8589934592 -- "$checker" scalar.json rules/retirement_words.json ./result.json "$yosys" "${parking[@]}" >check.log 2>&1
    )
}
check_alu_fault() {
    local program=$1 output=$2 edit=$3
    local design="alu_$output"
    # Change the physical ALU in a private copy. Keep the reference rules,
    # program, load layout, state widths and proof horizon identical.
    sed "$edit" core.v >"$design.v"
    if cmp -s core.v "$design.v"; then return 1; fi
    sed "s|read_verilog -sv core.v|read_verilog -sv $design.v|;s|write_json uncut.json|write_json $design.json|" uncut.ys >"$design.ys"
    "$yosys" -Q -s "$design.ys" >"$design.log"
    if check_program "$program" "$output" "$design.json"; then
        echo 'Undetected physical ALU mutation' >&2
        return 1
    fi
    grep -F 'data or successor disagreement' "$output/check.log"
    grep -Fq '"status": "FAIL"' "$output/result.json"
    test -s "$output/counterexample.json"
}
if [[ "$#" -ge 8 ]]; then
    check_program "$8" "$8" uncut.json
    if [[ "$check_mutants" == true ]]; then
        check_alu_fault "$8" fault-mask 's/alu_out = reg_op1 & reg_op2;/alu_out = reg_op1 | reg_op2;/'
        check_alu_fault "$8" fault-shift 's/reg_op1 << /reg_op1 >> /g'
    fi
    printf '{"status":"PASS","model":"%s","one_program":true}\n' "$mode" >suite.json
    exit
fi
for n in count32 count64 count4x8 shift32 crc32; do
    check_program "$n" "$n" uncut.json
done
check_alu_fault crc32 fault 's/alu_out = reg_op1 \^ reg_op2;/alu_out = reg_op1 | reg_op2;/'
mismatch=fault/counterexample.json
printf '{"status":"PASS","model":"%s","alu_mutant":"FAIL","counterexample":"%s"}\n' "$mode" "$mismatch" >suite.json
