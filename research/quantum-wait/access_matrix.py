"""Run address-aligned Quantum access probes with the unmodified APB simulator."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]/'tests/spec/selection'))
from quantum import assemble, module
from quantum_wave import SIGNALS, measure, sample, save_excerpt, save_vcd

BASE = (254, 255, 256, 257, 258)
VARIANTS = {'aligned': (BASE+(7, 8, 31, 32), 1),
            'relocated': ((255, 256, 257), 1),
            'phase': ((255, 256, 257), 1),
            'loop': ((31, 32, 255, 256, 257), 3)}
BUDGET = 4096


def build(case, variant, dest, checkers):
    source_dir = HERE/'programs'
    source = (source_dir/(case+'.S')).read_text()
    data = (source_dir/'probe.inc').read_bytes()
    dest.mkdir(parents=True, exist_ok=True)
    (dest/'probe.inc').write_bytes(data)
    prefix = f'.set iterations,{VARIANTS[variant][1]}\n'
    if variant == 'relocated':
        prefix += '.set relocate,1\n'
    binary = assemble(dest, prefix+source)
    checks = {name: impl.scan_linked_code(binary, len(binary)) for name, impl in checkers.items()}
    if any(checks.values()):
        raise ValueError(f'{case}/{variant}: upstream post-link checker findings: {checks}')
    return dict(sha256=hashlib.sha256(binary).hexdigest(), bytes=len(binary), findings=checks)


def commands(folder, q, variant):
    cmd = [dict(cmd='load', core=0, bin=str(folder/'code.bin')),
           dict(cmd='poke', name='sfr_config', value=0),
           dict(cmd='clock', core=0, style='fixed', div_int=q, div_frac=0)]
    if variant == 'phase':
        cmd.extend([dict(cmd='poke', name='sfr_ctrl', value=0x100),
                    dict(cmd='delay', cycles=43)])
    cmd.extend([dict(cmd='start', cores=[0], restart=True, clkdiv_restart=variant!='phase'),
                dict(cmd='fifo_write', bank=0, value=73),
                dict(cmd='run', cycles=BUDGET, stop_on_trap=False), dict(cmd='fifo_drain', bank=0)])
    return cmd


def run(exe, converter, directory, q, variant):
    prefix = directory/f'q{q}'
    config = prefix.with_suffix('.json')
    fst = prefix.with_suffix('.fst')
    config.write_text(json.dumps(dict(fclk_mhz=350, trace=dict(file=str(fst)),
                                      commands=commands(directory,q,variant))))
    raw = subprocess.run([exe, config], cwd=directory, check=True, capture_output=True,
                         text=True, timeout=45)
    prefix.with_suffix('.log').write_text(raw.stdout)
    assert '[selftest]' in raw.stdout and '-> PASS' in raw.stdout
    fifo = [int(w,16) for w in re.findall(r'\[fifo_drain\]\s+\[\d+\] = 0x([\da-fA-F]+)',raw.stdout)]
    vcd = subprocess.check_output([converter, fst], text=True, timeout=45)
    edges = sample(iter(vcd.splitlines()), BUDGET)
    row = measure(edges)
    assert fifo == [word for _,word in row['fifo_writes']], (directory,q,fifo,row)
    assert not any(r['trap'] for r in edges)
    assert row['all_grants_on_quantum']
    # Compare every completed write to the first available pulse since its assertion.
    assert all(next(r['cycle'] for r in edges[a:] if r['quantum']) == b
               for a,b in row['write_windows'])
    # Startup can add a phase transient. Check the full divider train following the
    # first settled pair and record the transient spacings separately.

    pulses = [r['cycle'] for r in edges if r['quantum']]
    spacings = [b-a for a,b in zip(pulses,pulses[1:])]
    last_deviation = max((i for i,d in enumerate(spacings) if d!=q), default=-1)
    assert len(spacings)-last_deviation-1 >= 3
    row['steady_from_pulse'] = pulses[last_deviation+1]
    return row, edges, fifo, vcd


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('upstream',type=Path)
    parser.add_argument('out',type=Path)
    parser.add_argument('--simulator', type=Path, help='Defaults to upstream/build/bio_sim')
    parser.add_argument('--prepare-only', action='store_true', help='Assemble and check A–E for the board')
    parser.add_argument('--comparison-checker', type=Path, help='Optional second upstream bio_errata_check.py')
    parser.add_argument('--fst2vcd', default='fst2vcd')
    args = parser.parse_args()
    out = args.out.resolve()
    waves = out/'waveforms'
    waves.mkdir(parents=True, exist_ok=True)
    upstream = args.upstream.resolve()
    sys.path.insert(0,str(upstream/'sw'))
    checkers = {'main': module('upstream_errata', upstream/'sw/bio_errata_check.py')}
    if args.comparison_checker:
        checkers['comparison'] = module('comparison_errata', args.comparison_checker.resolve())
    exe = (args.simulator or upstream/'build/bio_sim').resolve()
    builds = {}
    results = []
    for variant,(dividers,iterations) in VARIANTS.items():
        if args.prepare_only and variant != 'aligned':
            continue
        for case in 'ABCDE':
            folder = out/variant/case
            built = build(case, variant, folder, checkers)
            builds[f'{variant}/{case}'] = built
            if args.prepare_only:
                continue
            for q in dividers:
                row, edges, fifo, vcd = run(exe,args.fst2vcd,folder,q,variant)
                if case in 'ABC':
                    assert fifo == [74]+[75]*iterations
                    assert len(row['write_windows']) == {'A':0,'B':1,'C':2}[case]*iterations
                if variant == 'aligned' and q in (255,256):
                    points = sorted(set(row['wait_assertions'][:4]+row['grant_edges'][:6]+
                                        (row['repeated_projection'] or [])+
                                        [c for c,_ in row['fifo_writes']]))
                    if case in 'BCDE':
                        save_vcd(waves/f'{case}-{q}.vcd', iter(vcd.splitlines()),
                                 edges[max(0,min(points)-3)]['ps'], edges[min(BUDGET-1,max(points)+4)]['ps'])
                    save_excerpt(waves/f'{case}-{q}.csv',edges,points)
                results.append(dict(variant=variant,case=case,q=q,fifo=fifo,sha256=built['sha256'],**row))
                print(variant,case,q,fifo,flush=True)
    (out/'images.json').write_text(json.dumps(builds,indent=2)+'\n')
    if args.prepare_only:
        return
    with (out/'measurements.csv').open('w') as f:
        writer=csv.DictWriter(f, fieldnames=results[0].keys(), lineterminator='\n')
        writer.writeheader()
        for row in results:
            writer.writerow({k:json.dumps(v,separators=(',',':')) if isinstance(v,list) else v
                             for k,v in row.items()})
    (out/'signals.json').write_text(json.dumps(SIGNALS,indent=2)+'\n')


if __name__=='__main__':
    main()
