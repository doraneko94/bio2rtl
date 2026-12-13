"""Preserve first divergences, injected counterexamples and unresolved stage diagnostics."""
from pathlib import Path
import argparse
from collect import read,write


def summarize(work):
    r=work/'reg'
    baseline=read(work/'baseline/open_drain_handshake/result.json')
    reserved=read(work/'holdout/open_drain_handshake_alt/result.json')
    invalid=read(r/'invalid-final/results.json')
    for name, rec in invalid.items():
        rec['classification']='ERROR' if name=='oversize' else 'UNSUPPORTED'
        rec['expected_rejection']=True
    return dict(
        partial_clear=dict(input='open_drain_handshake',row=0, external_reset_gpio=3,
            expected=dict(DATA=0,OE=65536),observed=dict(DATA=0,OE=0),
            baseline=baseline['rtl_reference'],holdout_first_transfer=reserved['induction'],
            regression='word_updates::gpio::cuts::tests::clearing_one_direction_preserves_other_enabled_pads',
            source='src/word_updates/gpio/cuts.rs', first_wrong_stage='word DAG cut interpreted a clear of one varying OE bit as a clear of every bit',
            final=read(work/'ship/open_drain_handshake/results.json')['induction']),
        boundary_alias=dict(input='programmable_reload_timer',net='PAD24_OE',collapsed_to='PAD16_OE',
            cell='xgpio_cell_243',terminal='Y', assessment='independent exported schematic netlist lost distinct tied top-level ports',
            regression='tests/practical/xschem.py', source='src/routing/emit.rs',
            final=read(work/'schematics-shipping/summary.json')['programmable_reload_timer']),
        release=dict(affected=['counter_capture_8bit','serial_pdm_8bit'],first_wrong_operation='close after mocked service release rejection',
            old='success displayed; grant unavailable for retry',new='release retry preserves the original host grant with drive disabled',
            worker='closed reply channel or panic produces an error, joins worker and attempts release',
            regression='tests/practical/stimulus.rs',observed=(r/'host-shipping.log').read_text().splitlines()),
        baseline_observer=dict(input='dual_lane_nonlinear_filter',stage='score buffered external GPIO observation',
            original_ACLK=1280,first_publication_ACLK=1307,next_release_ACLK=1536,
            explanation='The next stimulus did not end the publication window for the preceding input.',
            original=read(work/'baseline/dual_lane_nonlinear_filter/result.json')['official']),
        stimulus_mutations=read(r/'shipping-mutants/results.json'),timing_mutations=read(r/'multiple-negatives/results.json'),
        shared_mutations=read(r/'shared-mutants/result.json'),resource_deadline_mutations=read(r/'resource-check/results.json'),
        invalid=invalid,
        package_faults=dict(source='tests/practical/validate_wiring.py', observation=(r/'wiring.log').read_text().splitlines()[-1]),
        host_order_counterexample=dict(input='programmable_reload_timer',reset_variant=2,aclk=33124,
            generated='00000000/00000000',official='00000000/01ff0000',declared_standard_variant=0),
        unsupported_or_bounded={
            'sample_induction_and_strict_filters':'Short and long nonlinear lanes exceed monolithic SAT or strict mapping budgets. Scheduled sample partitions prove arithmetic and binding only.',
            'wide_board':'variable_shift_engine needs 22 inputs and eight outputs. Generic header layout rejects; 22 inputs and eight board LEDs fit on distinct sites.',
            'large_xschem':'Both shared schematics route and resolve symbols. Xschem SPICE emission exceeded the 90 s per-design budget before terminal comparison.',
            'cycle':'These sixteen machines did not meet existing cycle-equivalent deploy requirements. Independent existing cycle fixtures were exercised.',
            'sizing':'Conservative word bounds for reload count (32 instead of 8) and rolling population (32 instead of 3) inhibit package selection.',
            'pin_model':'The package search reported partial implementations only; the full specialized-IC comparison is NOT_APPLICABLE on this corpus.',
            'physical':'Dabao FCLK and every board, IC and firmware interaction NOT_TESTED on physical devices.'})

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('work','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    write(a.out,summarize(a.work))
