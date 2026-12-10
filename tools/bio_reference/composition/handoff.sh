#!/usr/bin/env bash
# Reuse the actual reset-entry CPU netlist and its image-derived entry monitor.
set -euo pipefail
yosys=$(realpath "$(command -v "$2")")
cd "$1/reset-entry"
echo '{"status":"INCOMPLETE"}' >handoff.json
cat >handoff.ys <<'YS'
read_json entry.json
read_verilog entry.v
hierarchy -check -top reset_entry
proc
flatten
opt
check -assert
# Both reset edges see a word from the loaded image. Check that this can occur.
sat -seq 2 -set rst 1 -set image_response 1 -prove-skip 1 -prove image_response 0 -falsify
sat -seq 13 -set rst 0 -set-at 1 rst 1 -set-at 2 rst 1 -set-at 1 image_response 1 -set-at 2 image_response 1 -prove-skip 12 -prove joined 1
# If the previous RAM response is not held on the second edge, does the
# official controller drain it and reach the established first instruction?
# Keep the old response and its data arbitrary, including non-image values.
sat -seq 2 -set rst 1 -set-at 2 dut.halt 0 -prove-skip 1 -prove dut.halt 1 -falsify
sat -seq 3 -set rst 0 -set-at 1 rst 1 -set-at 2 rst 1 -set-at 2 dut.halt 0 -prove-skip 2 -prove drained 1 -verify
sat -seq 13 -set rst 0 -set-at 1 rst 1 -set-at 2 rst 1 -set-at 2 dut.halt 0 -prove-skip 12 -prove joined 1 -verify
YS
/usr/bin/time -f '%e %M %x' -o handoff.tsv "$yosys" -Q -s handoff.ys >handoff.log
mapfile -t answers < <(sed -n 's/^SAT proof finished - model found: FAIL!$/FAIL/p;s/^SAT proof finished - no model found: SUCCESS!$/PASS/p' handoff.log)
[[ ${#answers[@]} == 5 && ${answers[0]} == FAIL && ${answers[2]} == FAIL && ${answers[3]} == PASS && ${answers[4]} == PASS ]]
printf '{"both_resets_read_loaded_values":{"reachable_in_cpu_cone":true,"first_instruction":"%s"},"two_resets_with_quantum_hold_clear_at_second":{"reachable_in_cpu_cone":true,"pending_cleared":"PASS","first_instruction":"PASS"},"host_establishes_hold_condition":"NOT_PROVED"}\n' "${answers[1]}" >handoff.json

# Source of the second-edge condition. Leave both response flops unrestricted,
# including the actual word that a stale registered external read may supply.
sed '/^sat /,$d' handoff.ys >response-origin.ys
cat >>response-origin.ys <<'YS'
sat -seq 2 -set rst 1 -set-at 1 image_response 1 -set-at 1 dut.halt 0 -prove-skip 1 -prove rst 0 -falsify
sat -seq 2 -set rst 1 -set-at 1 image_response 1 -set-at 1 dut.halt 0 -prove-skip 1 -prove dut.halt 0
YS
/usr/bin/time -f '%e %M %x' -o response-origin.tsv "$yosys" -Q -s response-origin.ys >response-origin.log
mapfile -t origin < <(sed -n 's/^SAT proof finished - model found: FAIL!$/FAIL/p;s/^SAT proof finished - no model found: SUCCESS!$/PASS/p' response-origin.log)
[[ ${#origin[@]} == 2 && ${origin[0]} == FAIL ]]
printf '{"first_reset_has_checked_ram_word_and_hold_clear":"SAT","second_reset_hold_clear":"%s","scope":"The first edge premises must follow from the previous running image and actual RAM ownership, address, response and clock sequence. Cold host reachability remains unproved."}\n' "${origin[1]}" >response-origin.json
