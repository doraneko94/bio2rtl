#!/usr/bin/env bash
# The pin inductors establish these delays for every frame, including when a
# host starts a slot at an arbitrary phase of either 100 MHz/200 timebase.
set -euo pipefail
master=$(realpath "$1")
slave=$(realpath "$2")
z3=$(realpath "$(command -v "$3")")
for root in "$master" "$slave"; do
    grep -q '"reference_clock_hz": 100000000,' "$root/published/sampled_proof.json"
    for layout in registered-bus-sampled registered-bus-sampled-dabao; do
        grep -q '"L3": "PASS"' "$root/$layout/joined/result.json"
        grep -q '"period": 200,' "$root/$layout/joined/result.json"
    done
done
cd "$slave"
cat >phase.smt2 <<'SMT'
(set-logic QF_LRA)
; Fabric clock periods since an arbitrary external falling or rising edge.
; Two-stage synchronization followed by sampling every 200 clock periods.
; Close both ends to cover boundary phase in this digital clock model.
(declare-const delay Real)
(assert (and (<= 2 delay) (<= delay 202)))
(define-fun asserting-zero () Real (+ delay 200))
(define-fun releasing-zero () Real (+ delay (* 23 200)))
(define-fun write-sense () Real (- (+ delay (* 12 200)) 2))
(define-fun presence-start () Real (+ delay (* 16 200)))
(define-fun presence-end () Real (+ presence-start (* 60 200)))
; The master's prior snapshot pipeline samples DQ 2 clocks before its tick.
(define-fun master-read () Real (- (* 6 200) 2))
(define-fun presence-sense () Real (- (* 35 200) 2))
(push)
(assert (or (>= asserting-zero master-read) (<= releasing-zero master-read)
            (<= master-read 600) (>= master-read 1500)
            (<= write-sense 600) (>= write-sense 6400)
            (< presence-start 1500) (> presence-start 6000)
            (>= presence-start presence-sense) (<= presence-end presence-sense)
            (> releasing-zero 6000)))
(check-sat)
(pop)
(push)
(assert (= delay 2))
(check-sat)
(pop)
(push)
(assert (= delay 202))
(check-sat)
(pop)
SMT
/usr/bin/time -f '%e %M %x' -o phase.tsv "$z3" phase.smt2 >phase.answers
diff -u <(printf '%s\n' unsat sat sat) phase.answers
