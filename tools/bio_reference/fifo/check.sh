#!/usr/bin/env bash
# Prove full data ordering on the pinned FIFO with its SMT memory intact.
set -euo pipefail
rtl=$(realpath "$1/rtl/regfifo.v")
out=$(realpath -m "$2")
yosys=$(realpath "$(command -v "$3")")
solver=$(realpath "$(command -v "$4")")
here=$(dirname "$(realpath "$0")")
mkdir -p "$out"
cd "$out"
echo '{"status":"INCOMPLETE"}' >result.json
echo "3bf2945abf30fdc51d943827ad47f438fbf3dbfe1f0905d8c817cf3bda883a4d  $rtl" | sha256sum -c
cp "$rtl" regfifo.v
/usr/bin/time -f '%e %M %x' -o model.tsv "$yosys" -Q -p 'read_verilog regfifo.v; hierarchy -top regfifo; proc; opt; memory_dff -nordff; memory_collect; opt; write_smt2 -wires official.smt2' >model.log
awk -f "$here/compact-mask.awk" official.smt2 >compact.smt2
cat compact.smt2 "$here/order.smt2" >proof.smt2
/usr/bin/time -f '%e %M %x' -o proof.tsv timeout 1800 "$solver" proof.smt2 >answers
diff -u <(printf '%s\n' unsat unsat unsat unsat sat) answers
# A reachable witness uses a synchronous reset, nine pushes, then a blocked
# tenth write, simultaneous reads/writes and a complete drain.
cp compact.smt2 reach.smt2
for ((i=0;i<=25;i++)); do echo "(declare-const s$i |regfifo_s|)" >>reach.smt2; done
for ((i=0;i<25;i++)); do
    reset=false; we=false; re=false
    if ((i==0)); then reset=true; fi
    if ((i>=1 && i<=12)); then we=true; fi
    if ((i>=11)); then re=true; fi
    cat >>reach.smt2 <<SMT
(assert (|regfifo_t| s$i s$((i+1))))
(assert (= (|regfifo_n reset| s$i) $reset))
(assert (= (|regfifo_n we| s$i) $we))
(assert (= (|regfifo_n re| s$i) $re))
(assert (= (|regfifo_n wdata| s$i) (_ bv$i 32)))
SMT
done
cat >>reach.smt2 <<'SMT'
(assert (= (|regfifo_n level| s10) #x9))
(assert (not (|regfifo_n writable| s10)))
(assert (= (|regfifo_n level| s11) #x9))
(assert (and (|regfifo_n writable| s12) (|regfifo_n readable| s12)))
(assert (= (|regfifo_n rdata| s12) (_ bv2 32)))
(assert (= (|regfifo_n rdata| s20) (_ bv12 32)))
(assert (= (|regfifo_n level| s25) #x0))
(check-sat)
SMT
/usr/bin/time -f '%e %M %x' -o reach.tsv timeout 1800 "$solver" reach.smt2 >reach-answer
diff -u <(echo sat) reach-answer
echo '{"status":"PASS","scope":"official regfifo component at effective clock edges","ram_words":8,"word_bits":32,"max_accepted_unread":9,"reset_base":"UNSAT","control_induction":"UNSAT","arbitrary_old_position_induction":"UNSAT","new_tail_induction":"UNSAT","wrong_head":"SAT","reach_full_wrap_and_drain":"SAT"}' >result.json
