#!/usr/bin/env bash
# The initialized L3 certificate establishes two synchronizer stages and the
# number of fabric edges per capture. Check the transmitter's bit windows.
set -euo pipefail
out=$(realpath "$1")
solver=$(realpath "$(command -v "$2")")
period=${3:-125}
frequency=${4:-1200000}
[[ $period =~ ^[1-9][0-9]*$ && $frequency =~ ^[1-9][0-9]*$ ]]
cd "$out"
for p in registered-bus-sampled{,-dabao}/joined/result.json; do
    grep -q '"L3": "PASS"' "$p"
    grep -Fq "\"period\": $period," "$p"
done
grep -Fq "\"reference_clock_hz\": $frequency," published/sampled_proof.json
cat >phase.smt2 <<SMT
(set-logic QF_LIA)
; Time zero is the first fabric edge sampling a low start bit.
; The next actual Quantum samples it through the two earlier fabric edges.
(declare-const capture Int)
(declare-const bit Int)
(assert (and (>= (- capture 2) 0) (< (- capture $period 2) 0)))
(assert (and (<= 0 bit) (<= bit 9)))
(define-fun sample () Int (- (+ capture (* (+ 4 (* 8 bit)) $period)) 2))
(define-fun relative () Int (- sample (* $((8*period)) bit)))
(push)
(assert (or (< relative $((4*period))) (> relative $((5*period-1)))))
(check-sat)
(pop)
(push)
; Finish examining the stop bit before the next back-to-back start.
(assert (= bit 9))
(assert (>= (+ sample 2) $((80*period))))
(check-sat)
(pop)
(push)
(assert (= relative $((5*period-1))))
(check-sat)
(pop)
(push)
(assert (= relative $((4*period))))
(check-sat)
(pop)
SMT
/usr/bin/time -f '%e %M %x' -o phase.tsv "$solver" phase.smt2 >phase.answers
diff -u <(printf '%s\n' unsat unsat sat sat) phase.answers
