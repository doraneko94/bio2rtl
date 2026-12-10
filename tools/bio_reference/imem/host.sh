#!/usr/bin/env bash
# Yosys 0.9 accepts scalar ports in place of the APB SystemVerilog interface.
set -euo pipefail
rtl=$(realpath "$1/rtl/bio_bdma.sv")
out=$(realpath -m "$2")
yosys=$(realpath "$(command -v "$3")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
echo "40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd  $rtl" | sha256sum -c
sed -n '1709,1764p' "$rtl" | sed 's/apbs_imem\[j\]\.//g;s/\[j\]//g' >host_logic.svh
sed -n '1820,1827p' "$rtl" | sed 's/\[j\]//g' >ram_ports.svh
sed -n '1691,1701p' "$rtl" >read_mux.svh
wrapper=$(dirname "$rtl")/ram_1rw_s.sv
clock_cell=$(dirname "$rtl")/lib/icg.v
echo "683121f78742d4777babd44a2f2ef5418bdaef4e0e29eb379e513cf774b56ba9  $wrapper" | sha256sum -c
echo "0b5b99c34f691969ae12fff4ea3c59d7fc0b965fa98fc83067eb35a64e7686a1  $clock_cell" | sha256sum -c
# Scalarize the test interface for Yosys 0.9, keeping its signals arbitrary.
sed -n '94,142p' "$wrapper" | sed 's/rbif.slave rbs     ,/input ramclk,ramcen,ramgwen,input [AW-1:0] ramaddr,input [DW-1:0] ramwen,ramwdata,input [15:0] ramtrm,output [DW-1:0] ramrdata,/; s/rbs\.//g; s/parameter bit TCM/parameter TCM/' >bist_mux.sv
sed -n '183,205p' "$clock_cell" | sed 's/endmodule : CLKCELL_MUX2/endmodule/' >clock_mux.sv
sed -n '211,246p' "$wrapper" | sed 's/\.rbs     (rbs      )/.ramclk(ramclk),.ramcen(ramcen),.ramgwen(ramgwen),.ramaddr(ramaddr),.ramwen(ramwen),.ramwdata(ramwdata),.ramtrm(ramtrm)/' >physical_port.svh
sed -n '251,257p' "$wrapper" >macro_pins.svh
cp "$fixture/"{host,macro_port}.sv .
cat >host.ys <<'END'
read_verilog -sv host.sv
hierarchy -check -top host
proc
flatten
opt
check -assert
END
# A full upstream APB transfer at fclk/pclk=8. On the last idle high-to-low
# boundary (step 32) the next command can start from the same drained port.
for mode in write read unselected; do
    seq="-set psel 0 -set penable 0"
    if [[ $mode != unselected ]]; then
        for ((t=9;t<=24;t++)); do seq+=" -set-at $t psel 1"; done
    fi
    for ((t=17;t<=24;t++)); do seq+=" -set-at $t penable 1"; done
    if [[ $mode == read ]]; then seq+=" -set pwrite 0"; else seq+=" -set pwrite 1"; fi
    # Divide at the expected effective write so its value and uniqueness are both checked.
    for interval in "5 19 0" "20 20 1" "21 32 0"; do
        read -r first last expected <<<"$interval"
        if [[ $mode != write ]]; then expected=0; fi
        proof="-prove writing $expected"
        if [[ $expected == 1 ]]; then proof+=" -prove full_word_matches 1"; fi
        echo "sat -seq $last $seq -prove-skip $((first-1)) $proof -verify" >>host.ys
    done
    if [[ $mode == read ]]; then
        echo "sat -seq 24 $seq -prove-skip 16 -prove reading_word 1 -verify" >>host.ys
        echo "sat -seq 24 $seq -prove-skip 23 -prove readback_matches 1 -verify" >>host.ys
    fi
done
cat >>host.ys <<'END'
design -reset
read_verilog -sv host.sv
hierarchy -check -top host -chparam CHECK_OWNERSHIP 1
proc
flatten
opt
check -assert
# Exact local-source selection for arbitrary bank ownership, byte masks, and
# address/data. Idle host inputs drain the synchronizer even if ownership changes.
sat -seq 1 -prove ownership_matches 1 -verify
sat -seq 5 -set psel 0 -prove-skip 4 -prove host_write_pending 0 -verify
sat -seq 5 -set psel 0 -set-at 5 core_enabled 0 -prove-skip 4 -prove writing 0 -verify
sat -seq 5 -set psel 0 -set-at 5 mem_wstrb 0 -prove-skip 4 -prove writing 0 -verify
sat -seq 5 -set psel 0 -set-at 5 mem_valid 0 -prove-skip 4 -prove writing 0 -verify
sat -seq 5 -set psel 0 -set-at 5 cpu_store 0 -prove-skip 4 -prove writing 0 -verify
# The host transfer alone cannot certify the initial state of the other master.
# Observe only the physical write predicate at this interface.
sat -seq 5 -set psel 0 -set-at 5 core_enabled 1 -prove-skip 4 -prove writing 0 -show writing -falsify
design -reset
read_verilog -sv clock_mux.sv bist_mux.sv macro_port.sv
hierarchy -check -top macro_port
proc
flatten
opt
check -assert
sat -prove ok 1 -verify
END
/usr/bin/time -o proof.tsv -f '%e %M %x' timeout 120 prlimit --as=4294967296 -- "$yosys" -Q -s host.ys >proof.log
echo '{"status":"PASS","host_silence_alone_implies_no_write_at_transfer":"FAIL on bank interface with unconstrained CPU port; CPU reachability is a separate obligation","store_free_cpu_and_drained_host_prevent_writes_under_either_owner":"PASS","normal_macro_path":"PASS for clock, chip/write enable, all 32 write-mask and data bits, address and synchronous readback through the official BIST mux with both test modes off; all test drivers arbitrary. Observations at effective RAM clocks.","ownership":"In normal registered RAM mode only this bank host strobe or this bank local CPU store can write. Four idle ACLKs drain the APB strobe. At and after handover a CPU valid local store still needs to be excluded.","scope":"Disabled bank APB port through registered-RAM instance pins; arbitrary sync flops before eight idle edges, stable address/data through eight setup and eight access edges. Exactly one intended full-word write; reads and unselected banks have zero writes after drain. At the end of read access each of four bank selections returns the full word through the official capture and priority mux given the proved synchronous RAM read. Includes all input addresses and data; excludes gate/DFT timing and physical CDC."}' >result.json
