#!/usr/bin/env bash
# Check the full official 1K-word RAM macro, retaining its SMT array.
set -euo pipefail
rtl=$(realpath "$1/rtl/lib/bioram1kx32.v")
out=$(realpath -m "$2")
yosys=$(realpath "$(command -v "$3")")
z3=$(realpath "$(command -v "$4")")
fixture=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
echo "6e23dd8cd92181e630e653454a41305e41bb239590a0cc58483d698673380a65  $rtl" | sha256sum -c
cp "$rtl" ram.v
cp "$fixture/bank.v" bank.v
/usr/bin/time -f '%e %M %x' -o model.tsv timeout 120 prlimit --as=4294967296 -- "$yosys" -Q -p \
    'read_verilog ram.v bank.v; hierarchy -top bank; proc; flatten; opt -mux_undef; memory_dff -nordff; memory_share; memory_collect; opt -full; clean -purge; write_smt2 -wires macro.smt2' >elaboration.log
cat macro.smt2 "$fixture/sweep.smt2" >proof.smt2
/usr/bin/time -f '%e %M %x' -o proof.tsv timeout 120 prlimit --as=4294967296 -- "$z3" proof.smt2 >answers
diff -u <(printf '%s\n' unsat sat unsat sat unsat unsat unsat) answers
cat proof.smt2 "$fixture/prefix.smt2" >prefix-proof.smt2
/usr/bin/time -f '%e %M %x' -o prefix.tsv timeout 120 prlimit --as=4294967296 -- "$z3" prefix-proof.smt2 >prefix-answers
diff -u <(cat answers; printf '%s\n' unsat unsat unsat sat sat) prefix-answers
cat macro.smt2 "$fixture/last_read.smt2" >last-read.smt2
/usr/bin/time -f '%e %M %x' -o last-read.tsv timeout 120 prlimit --as=4294967296 -- "$z3" last-read.smt2 >last-read-answers
diff -u <(printf '%s\n' unsat unsat unsat unsat sat) last-read-answers
cat >result.json <<'JSON'
{"status":"PASS","initial_memory":"arbitrary","words":1024,"bits_per_word":32,"verified_prefix_words":[960,1024],"scope":"At effective macro clocks complete ordered writes establish the selected prefix from any memory, preserve the unwritten suffix, and a following read or deselected cycle preserves every word. Synchronous readback matches. The handover from host to CPU requires its own no-write proof.","dropped_write_bit":"counterexample"}
JSON
