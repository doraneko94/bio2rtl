"""Collect shareable measurements from the normal entry points. Keeps earlier acceptance immutable."""
import argparse
from collections import Counter
import hashlib
import json
import re
from pathlib import Path

ROOT=Path(__file__).resolve().parents[3]


def read(path):
    return json.loads(path.read_bytes())


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def summarize(report):
    functions=report['functions']
    sel=report['semiconductor_selection']
    return dict(
        machine_sha256=report['machine_sha256'],
        image_bytes=report['bio_image_bytes'],
        internal_bits=sel['requirements']['internal_state_bits'],
        gpio_count=sel['requirements']['known_gpio_count'],
        proved_bounds=functions['evidence'].get('word_transfer',{}).get('initialized_state_bounds',[]),
        recovered_groups=[{'kind':g['kind'],'bits':g['width_bits'],'root':g['root'],
                           'actions':g['parameters']['actions']}
                          for g in report['architecture']['groups'] if 'actions' in g['parameters']],
        observed_groups=sorted({(g['kind'],g['width_bits']) for g in report['architecture']['groups']}),
        partial_datapaths=[{k:p[k] for k in ('part','packages','width','root','classification','conditions','source')}
                           for p in sel['functional_substitutions'] if 'bindings' in p],
        small_whole=[p['devices'] for p in sel['specialist_ics'] if p['coverage']=='CONDITIONAL_WHOLE'],
        mcu={p['part']:p['status'] for p in sel['microcontrollers']})


def regression(run):
    counts = re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored',
                        (run / 'rust.log').read_text())
    if not counts:
        raise ValueError('Missing Rust test results')
    area = {}
    reference = read(ROOT / 'docs/baseline/rust-release-checks.json')['examples']
    for name, expected in reference.items():
        actual = read(ROOT / 'build/release_regression' / name / 'circuit_specification.json')['standard_cells']
        area[name] = {}
        for view, previous in [('core', 'mapped_core'), ('including_support', 'with_support')]:
            cells = actual[view]
            assert cells['by_type'] == expected[previous]['by_type']
            assert abs(cells['area_um2'] - expected[previous]['area_um2']) < 0.00001
            area[name][view] = {'count': cells['count'], 'area_um2': cells['area_um2']}
    bitstreams = {name: digest(run / 'legacy-fpga' / name / 'ulx3s-85/top.bit')
                  for name in ('divider', 'i2c')}
    assert bitstreams == read(ROOT / 'docs/acceptance-hc/regression.json')['legacy_ulx3s_bitstream_sha256']
    demo = digest(run / 'capture/top.bit')
    assert demo == digest(ROOT / 'examples/counter_capture_8bit/fpga/top.bit')
    cycle = {}
    for suite, name in [('counter','sync1'), ('counter','sync2'), ('divider','divider')]:
        directory = run / 'cycle-replay' / suite
        proof = read(directory / name / 'clocked_pad_proof.json')
        cycle[f'{suite}/{name}'] = {k:proof[k] for k in ('status','reference_states','mapped_product_states',
                                                         'cold_boot_half_clocks')}
        cycle[f'{suite}/{name}']['direct_replay'] = (directory / f'{name}-direct.log').read_text().splitlines()[-1]
    return {
        'official_cycle_comparisons': cycle,
        'cargo_all_targets_all_features_locked': dict(zip(('passed','failed','ignored'),
                                                         (sum(map(int, col)) for col in zip(*counts)))),
        'tr1um': area, 'legacy_ulx3s_sha256': bitstreams, 'counter_capture_bitstream_sha256': demo,
        'counter_capture_settled_trace': (run / 'common.log').read_text().strip(),
        'clean_offline_release': (run / 'clean.log').read_text().strip().splitlines()[-1],
        'event_mutations': (run / 'event-mutations.log').read_text().splitlines(),
        'repaired_selection': read(run / 'repaired/summary.json'),
        'new_negative_cases': read(run / 'closure-negative.log')['rejected'],
        'conditional_event_transfers': {name: 'PASS' for name in ('divider4','i2c')
                                        if 'no model found: SUCCESS!' in
                                        (run / 'fixed' / name / 'event-transfer.log').read_text()},
        'wide_gpio_pin_contracts': {case: read(run / 'wide' / case / 'pin-contract/result.json')['status']
                                    for case in ('count32','count64','count4x8','shift32','crc32')},
        'wide_disconnected_d_counterexample': (run / 'wide/fault/counterexample.json').stat().st_size > 0
    }


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('run',type=Path)
    ap.add_argument('output',type=Path)
    args=ap.parse_args()
    folder=args.run
    baseline=read(ROOT/'docs/acceptance-hc/results.json')
    old_cores=read(ROOT/'docs/acceptance-hc/regression.json')['unknown_portable_rtl_sha256_identical_to_baseline']
    records={}
    for name,old in baseline.items():
        case=folder/'acceptance'/name
        result=read(case/'result.json')
        report=read(case/'spec/report.json')
        after=summarize(report)
        core=(case/'portable/core.sv').read_bytes()
        core_hash=hashlib.sha256(core).hexdigest()
        after['portable_sha256']=core_hash
        after['identical_to_previous_model']=core_hash==old_cores[name]
        after['identical_to_current_spec_model']=core==report['implementation_models']['files']['sampled-circuits.sv'].encode()

        assert old['selection']['sha256']==after['machine_sha256']
        proof=result['induction']['status']
        if proof=='FAIL' and 'ProofTimeout:' in (case/'induction.log').read_text():
            proof='TIMEOUT'
        before=dict(internal_bits=old['selection']['requirements']['internal_state_bits'],
                    reported_cuts=[(c['kind'],c['bits']) for c in old['selection']['cuts']],
                    architecture_proof=old['initialized_functional_graph'],
                    strict_deploy='UNSUPPORTED',model_rtl=old['generated_rtl']['status'],
                    fpga_bitstream=old['fpga'].get('pack',{}).get('status','NOT_GENERATED'),
                    tr1um=old['tr1um']['status'])
        after.update(architecture_proof=proof, project_generation=result['deploy']['status'],
                     strict_deploy='UNSUPPORTED',fpga=result['ulx3s']['status'],tr1um=result['tr1um']['status'],
                     finite_rtl=result['samples']['status'],official_apb=read(folder/'original-bio'/name/'apb-result.json'),
                     cells=result.get('mapped',{}).get('total_cells'),area_um2=result.get('mapped',{}).get('area_um2'),
                     routed_mhz=result.get('routed_mhz'),
                     resource_measurements={k:{m:v[m] for m in ('seconds','peak_kib')}
                                            for k,v in result.items() if 'peak_kib' in v},
                     spec_seconds=result['spec']['seconds'],spec_peak_kib=result['spec']['peak_kib'])
        if result['ulx3s']['status'] == 'PASS':
            after['ulx3s_bitstream_sha256'] = digest(case/'portable/ulx3s-85/top.bit')
        if name=='mixer':
            after['fpga_log_tail']=(case/'portable/ulx3s-85/synthesis.log').read_text().strip().splitlines()[-1].strip()
            after['budgets_seconds']={'tr1um':60,'architecture_process':150,'individual_sat':120}
        records[name]={'cohort':'reserve' if name.endswith('_reserve') else 'acceptance','before':before,'after':after}
    additional={}
    for case in sorted((folder/'new').iterdir()):
        if case.is_dir():
            additional[case.name]=dict(selection=summarize(read(case/'spec/report.json')),checks=read(case/'results.json'))
    fixed=read(folder/'fixed/summary.json')
    startup_records = {}
    for name in fixed:
        record = read(folder/'fixed'/name/'report.json').get('historical_source_startup')
        if record:
            startup_records[name] = record
    partition=read(folder/'fixed/filter/partition/summary.json')
    result={'baseline':'5bb718de81d87c37c06b9576ad4e62d2ca582499',
            'additional_contract_freeze':'dd44c23','original_and_reserve':records,'additional':additional,
            'regressions':regression(folder),
            'fixed_44':dict(monolithic=dict(Counter(r['initialized_graph_check'] for r in fixed.values())),
                            filter_partition={'status':partition['status'],'publication':partition['publication'],
                                              'obligations':dict(Counter(o['status'] for o in partition['obligations']))},
                            historical_startup_records=startup_records,
                            selection=read(folder/'fixed-selection.json')['input_counts'],
                            original_units=read(folder/'fixed/unit-scores.json')),
            'scopes':'Finite external pad traces and initialized inductive sampled equivalence are separate. Matching a partial datapath assumes external control and publication. Hardware NOT_TESTED.'}
    args.output.write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')


if __name__=='__main__':
    main()
