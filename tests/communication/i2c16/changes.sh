#!/usr/bin/env bash
# Check the decoded branches of the pinned C build against arbitrary GPIO words.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cli=$(realpath "$1")
out=$(realpath "$2")
solver=$(realpath "$(command -v "${3:-z3}")")
"$cli" analyze-timing "$out/program.dis" -c "$here/bio2rtl.toml" >"$out/gpio-changes.json"
awk '
    /"consecutive_gpio_change_branches": \[/ {active=1; next}
    active && /\]/ {exit}
    active && /"gpio":/ {gpio=$2+0}
    active && /"pc":/ {pc=$2+0}
    active && /"taken_on_change":/ {print pc, gpio, $2}
' "$out/gpio-changes.json" >"$out/gpio-branches.txt"
diff -u <(printf '%s\n' '94 17 true' '114 16 false') "$out/gpio-branches.txt"
cat >"$out/gpio-branches.smt2" <<'SMT'
(set-logic QF_BV)
(declare-const previous (_ BitVec 32))
(declare-const current (_ BitVec 32))
(define-fun delta () (_ BitVec 32) (bvxor current previous))
(define-fun change17 () Bool (distinct ((_ extract 17 17) current) ((_ extract 17 17) previous)))
(define-fun change16 () Bool (distinct ((_ extract 16 16) current) ((_ extract 16 16) previous)))
; At 0x5e the instruction tests the sign after shifting the XOR left 14.
(define-fun taken94 () Bool (bvslt (bvshl delta (_ bv14 32)) (_ bv0 32)))
; At 0x72 the signed comparison is inverted and the shift count is 15.
(define-fun taken114 () Bool (bvsge (bvshl delta (_ bv15 32)) (_ bv0 32)))
(push 1) (assert (or (distinct taken94 change17) (distinct taken114 (not change16)))) (check-sat) (pop 1)
(push 1) (assert (and taken94 taken114)) (check-sat) (pop 1)
(push 1) (assert (and (not taken94) (not taken114))) (check-sat) (pop 1)
; Applying the first predicate to the adjacent pin must admit a mismatch.
(assert (distinct taken94 change16)) (check-sat)
SMT
"$solver" "$out/gpio-branches.smt2" >"$out/gpio-branches.answers"
diff -u <(printf '%s\n' unsat sat sat sat) "$out/gpio-branches.answers"
