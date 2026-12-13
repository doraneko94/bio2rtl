"""Collect independently rerun legacy checks and compare bitstreams/areas with the published baseline."""
import argparse
from collections import Counter
import re
import sys
from collect import ROOT, read, select, sha, validate, write
from evaluate import summarize
from pathlib import Path

sys.path.insert(0, str(ROOT/'examples/performance'))
from wiring import configuration


def measure(work):
    reg = work/'reg'
    fixed = read(reg/'shipping-fixed/summary.json')
    counts = Counter()
    methods = {'Periodic CPU publication with edge capture','Independent timer PWM, edge capture and CPU publication',
               'Timer external count and independent capture to SRAM','PIO snapshot with request-paced DMA'}
    for name in fixed:
        report = read(reg/'shipping-fixed'/name/'report.json')
        validate(report)
        products = [v for v in summarize(report).values() if v['status'] in ('CONDITIONAL','DESIGN_CANDIDATE')]
        counts.update(dict(candidates=bool(products), multiple_resources=any(
            o['method'] in methods for p in products for o in p['options'])))
    graph = Counter(x['initialized_graph_check'] for x in fixed.values())
    partition = read(reg/'shipping-fixed/filter/partition/summary.json')
    assert partition['publication'] == partition['status'] == 'PASS'
    assert all(x['status']=='PASS' for x in partition['obligations'])
    rust = sum(map(int,re.findall(r'^test result: ok\. (\d+) passed;', (reg/'rust-final.log').read_text(),re.M)))
    phase = Counter(c['kind'] for v in read(reg/'phase/results.json').values() for c in v['phase'])
    def contracts(folder):
        result = {}
        for f in folder.glob('*/deployment/report.json'):
            rec = read(f)
            side = next(p for p in f.parents[1].glob('*/result.json') if 'finite_pin_comparison' in read(p))
            result[f.parents[1].name] = dict(levels=rec['levels'],finite=read(side)['finite_pin_comparison'])
        return result
    legacy = {str(v.relative_to(reg/'older-fpga')):sha(v) for v in (reg/'older-fpga').rglob('*.bit')}
    assert legacy == read(ROOT/'docs/phase-source/regression.json')['reproduced_ulx3s_bitstream_sha256']
    i2c = {f.stem:read(f) for f in (reg/'i2c-peer').glob('*.json')}
    assert i2c == read(ROOT/'docs/performance/i2c/results.json')['observations']
    old = {str(f.parent.relative_to(reg/'performance')):len(configuration(read(f))['assignments'])
           for f in (reg/'performance').glob('*/*/report.json')}
    shared = {f.parent.name.removeprefix('portable-'):read(f)['levels'] for f in reg.glob('portable-*/result.json')}
    prior = read(ROOT/'docs/practical/verification.json')
    demos = {}
    for name, before in prior['demos'].items():
        mapped = reg/'practical-asic'/name
        proof = read(mapped/'sampled_proof.json')
        actual = sha(mapped/(name+'.structural.v'))
        assert actual == before['timed_asic']['mapped_structure_sha256']
        trace = read(reg/('clk-wait-'+name)/'trace.json')
        tick = next(t for t in trace['ticks'] if t['parked'] and t['aclk']>trace['last_divider_reset'])
        uf2 = work/'firmware'/name/'apps.uf2'
        drawing=mapped/'xschem'/(name+'_core.sch')
        assert sha(drawing)==sha(ROOT/'examples'/name/'asic/xschem'/drawing.name)
        demos[name] = dict(schematic_sha256=sha(drawing),mapped=select(proof,'total_cells by_type area_um2'),structural_sha256=actual,
            uf2_bytes=uf2.stat().st_size,uf2_sha256=sha(uf2),FCLK_assumed_Hz=700000000,quantum_divisor=14000,
            first_park_aclk=trace['first_park'],divider_restart_aclk=trace['last_divider_reset'],first_parked_snap=tick,
            APB=(reg/('clk-counter.log' if name.startswith('counter') else 'clk-pdm.log')).read_text().strip())
    tests = read(reg/'shipping-score.json')['frozen_score']
    data = dict(rust_all_targets_all_features=rust, fixed_reports=len(fixed), functional_units=tests,
        initialized=graph, initialized_including_partition=graph['PASS']+1, filter_partition_obligations=len(partition['obligations']),
        multi_event_conditionals={n:(reg/f'shipping-conditional-{n}.log').read_text().strip() for n in ('divider4','i2c')},
        MCU=counts,phase_circuits=phase, earlier_6_bio_packages=old, sample_rtl=(reg/'sample-all.log').read_text().splitlines(),
        cold=contracts(reg/'cold'), multiple_gpio=contracts(reg/'multiple'), shared_timing_startup=shared,
        demos=demos,counter_common_observations=(reg/'demo.log').read_text().splitlines()[-1],
        official_serial_PDM_full_sweeps=(reg/'pdm.log').read_text().count('65536 official APB output bits verified'),
        area=(reg/'area-10.log').read_text().splitlines(), bitstreams=legacy, identical_i2c_scenarios=len(i2c),
        wide_registered=[d.name for d in sorted((reg/'independent-wide').iterdir())
              if all((d/st/'faulty-contract.json').is_file() for st in ['init','step','readout'])
              and (d/'step/inductive/registered/contract-netlist.sha256').stat().st_size],
        cycle={}, hardware='NOT_TESTED')
    for path in [reg/'cycle-divider/divider-direct.log',reg/'cycle-counter/sync1-direct.log',reg/'cycle-counter/sync2-direct.log']:
        data['cycle'][path.stem]=path.read_text().splitlines()[-1] if path.is_file() else 'NOT_TESTED'
    assert rust>=165 and len(fixed)==44 and counts['candidates']==40 and counts['multiple_resources']==36
    assert sum(phase.values())==18 and len(old)==6 and len(shared)==8 and len(data['cold'])==11 and len(data['multiple_gpio'])==6
    data['pdm_stop_1kHz']=(reg/'stop-1khz.log').read_text().strip()
    data['aliases_and_pin_models']=(reg/'wiring.log').read_text().splitlines()[-1]
    return data


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ('work','out'):parser.add_argument(key,type=lambda s:Path(s).resolve())
    args=parser.parse_args()
    write(args.out,measure(args.work))
