"""Inventory every main.c in the stock compiler's sample directory without modifying its source."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from cohort import BIO_SIM_REVISION
from evaluate import ROOT, listing_image


def check_stock_inverter(cli_report, image, simulator, out):
    report = json.loads(cli_report.read_bytes())
    [feature] = report['functions']['features'].values()
    assert (feature['input'], feature['outputs'], feature['evidence']['truth_table']) == (0, {'1':0}, [1,0])
    whole = [report['allocation']['configurations'][s['configuration_index']]['devices']
             for s in report['semiconductor_selection']['specialist_ics']
             if s['coverage'] == 'CONDITIONAL_WHOLE']
    assert whole == [{'SN74HC04N':1}]
    levels = [0,0,1,1,0,1,0,0] * 8 + [1]
    fixture = out/'vectors.json'
    fixture.write_text(json.dumps(dict(input=levels, expected_data=[0 if x else 2 for x in levels], oe=2)))
    subprocess.run([sys.executable, ROOT/'examples/simulate_demo.py', image, fixture, simulator,
                    out/'apb', '--divider','500','--quantum-hz','50000'], check=True,timeout=180)
    return len(levels)


def inspect(cli, listing, dest, row):
    result = subprocess.run([cli, 'spec', listing, '-o', dest/'spec'], capture_output=True,
                            text=True, timeout=180)
    if result.returncode:
        row.update(report='ERROR', reason=result.stderr.strip())
        return
    report = json.loads((dest/'spec/report.json').read_bytes())
    functions = report['functions']
    row.update(report='PASS', features=[f['kind'] for f in functions['features'].values()],
               residual_items=len(functions['residual']),
               whole=sum(c['coverage']=='CONDITIONAL_WHOLE'
                         for c in report['semiconductor_selection']['specialist_ics']))
    deploy = subprocess.run([cli, 'deploy', listing, '-o', dest/'core'], capture_output=True,
                            text=True, timeout=180)
    row['sample_core'] = 'GENERATED' if not deploy.returncode else 'REJECTED'
    if deploy.returncode:
        row['reason'] = deploy.stderr.splitlines()[0].split(' For a supported')[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('bio_sim', 'cli', 'out'):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    subprocess.run(['git', '-C', args.bio_sim, 'archive', '-o', out/'source.tar', BIO_SIM_REVISION, 'sw'], check=True)
    subprocess.run(['tar', '-xf', 'source.tar'], cwd=out, check=True)
    results = {}
    for c in sorted((out/'sw').glob('*/main.c')):
        name = c.parent.name
        row = results[name] = {}
        compiled = subprocess.run([sys.executable, '-m', 'ziglang', 'build', f'-Dmodule={name}'],
                                  cwd=out/'sw', capture_output=True, text=True, timeout=180)
        (out/f'{name}.log').write_text(compiled.stdout + compiled.stderr)
        if compiled.returncode:
            row['build'] = 'ERROR'
            continue
        image = (c.parent/f'{name}.bin').read_bytes()
        row.update(build='PASS', bytes=len(image), sha256=hashlib.sha256(image).hexdigest())
        listing = c.parent/f'{name}.dis'
        row['listing_matches_binary'] = listing_image(listing)==image
        # Numeric objdump of the linked bytes, including relocations.
        elf = c.parent/'linked.o'
        subprocess.run(['riscv64-linux-gnu-objcopy','-I','binary','-O','elf32-littleriscv',
                        '-B','riscv','--rename-section','.data=.text,alloc,load,readonly,code,contents',
                        c.parent/f'{name}.bin',elf],check=True)
        canonical = c.parent/'numeric.dis'
        with canonical.open('w') as output:
            subprocess.run(['riscv64-linux-gnu-objdump','-dz','-M','numeric,no-aliases',elf],
                           check=True,stdout=output)
        for label, listing in [('official',c.parent/f'{name}.dis'), ('numeric',canonical)]:
            row[label] = {}
            inspect(args.cli.resolve(), listing, out/name/label, row[label])
        if name == 'invert':
            row['settled_data_oe'] = check_stock_inverter(out/name/'official/spec/report.json',
                c.parent/'invert.bin', (args.bio_sim/'build/bio_sim').resolve(), out/name)
    (out/'results.json').write_text(json.dumps(results, indent=2)+'\n')


if __name__ == '__main__':
    main()
