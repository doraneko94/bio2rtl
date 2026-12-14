"""Build with stock bio-sim, then score the unmodified offline spec CLI."""
import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path
from cohort import BIO_SIM_REVISION, HERE, cases, observations

ROOT = HERE.parents[2]


def run(args, **kw):
    return subprocess.run(args, check=True, timeout=180, **kw)


def build(case, sw):
    module = sw / case.name
    module.mkdir()
    source = ('distance.c' if case.form == 'distance' else
              'reproducer.c' if case.form == 'original' else
              'mailbox.c' if case.family == 'mailbox' else 'arithmetic.c')
    shutil.copyfile(HERE / source, module / 'main.c')
    (module / 'case.h').write_text(case.header())
    run([sys.executable, '-m', 'ziglang', 'build', f'-Dmodule={case.name}'], cwd=sw)
    return module / (case.name + '.dis')


def listing_image(listing):
    # bio-sim uses GNU word/halfword listings. Check that selection and APB
    # actually consume the same bytes, including the final halfword.
    rows = re.findall(r'^\s*[0-9a-f]+:\s+([0-9a-f]{4,8})\s+',listing.read_text(),re.MULTILINE)
    return b''.join(bytes.fromhex(word)[::-1] for word in rows)


def measure(cli, listing, out):
    run([cli, 'spec', listing, '-o', out])
    return selection(json.loads((out / 'report.json').read_bytes()))


def selection(report):
    configs = report['allocation']['configurations']
    return ((report['functions']['evidence'] or {}).get('connected_word_transfer', {}),
            [configs[s['configuration_index']] for s in report['semiconductor_selection']['specialist_ics']
             if s['coverage'] == 'CONDITIONAL_WHOLE'])


def assess(case, transfer, designs):
    same_transfer = transfer == case.transfer()
    if case.fault != '-':
        return not designs and not same_transfer
    if not same_transfer:
        return False
    if case.group == 'boundary':
        return not designs
    return len(designs) == 1 and designs[0]['devices'] == case.packages()


def verify(case, cli, listing, out, sim, designs, tools):
    from verify import formal, package_trace
    inputs, expected, oe, trained = observations(case)
    path = out/'vectors.json'
    path.write_text(json.dumps(dict(input=inputs, expected_data=expected, oe=oe)))
    apb = subprocess.run([sys.executable, ROOT/'examples/simulate_demo.py', listing.with_suffix('.bin'),
                          path, sim, out/'apb', '--divider','500','--quantum-hz','50000'],
                         text=True, capture_output=True, timeout=180)
    if case.fault != '-':
        match = re.search(r'observation (\d+)/(\d+): expected DATA/OE (0x\w+/0x\w+), observed (0x\w+/0x\w+)', apb.stderr)
        if apb.returncode != 1 or not match:
            raise ValueError(f'{case.name}: missing reachable counterexample: {apb.stderr}')
        return dict(witness=int(match[1]), expected=match[3], observed=match[4])
    if apb.returncode:
        raise ValueError(apb.stderr)
    formal(case, cli, listing, out, tools)
    if designs:
        package_trace(case, designs[0], out, inputs, expected, oe, trained)
    return dict(apb_points=len(inputs), formal='PASS', numbered_points=len(inputs)-trained if designs else 0)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('sim', type=Path, help='built stock bio-sim checkout')
    p.add_argument('cli', type=Path)
    p.add_argument('out', type=Path, help='new output directory')
    p.add_argument('--group', choices=['development','holdout','boundary','confirmation','independent','all'], default='all')
    p.add_argument('--images', type=Path, help='reuse the exact sw/ directory from an earlier run')
    p.add_argument('--observe', action='store_true', help='record baseline without enforcing improved recall')
    p.add_argument('--yosys',default='yosys')
    p.add_argument('--abc',default='berkeley-abc')
    args=p.parse_args()
    out=args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    sim=args.sim.resolve()
    if subprocess.check_output(['git','-C',sim,'rev-parse','HEAD'],text=True).strip() != BIO_SIM_REVISION:
        p.error(f'This benchmark uses bio-sim {BIO_SIM_REVISION}')
    if not args.images:
        run(['git','-C',sim,'archive','-o',out/'sources.tar','HEAD','sw'])
        run(['tar','-xf',out/'sources.tar','-C',out])
    results={}
    for case in cases():
        if args.group not in ('all',case.group):
            continue
        folder=out/case.name
        folder.mkdir()
        row=results[case.name]=dict(group=case.group, circuit=case.family, width=case.width,
                                    form=case.form, layout=case.layout, fault=case.fault)
        try:
            listing=(args.images.resolve()/case.name/(case.name+'.dis') if args.images else build(case,out/'sw'))
            image=listing.with_suffix('.bin').read_bytes()
            if listing_image(listing) != image:
                raise ValueError('Stock disassembly and linked image differ')
            row['image_sha256']=hashlib.sha256(image).hexdigest()
            transfer, designs=measure(args.cli.resolve(), listing, folder/'spec')
            row['whole']=len(designs)
            row['matched']=assess(case,transfer,designs)
            if not args.observe:
                row.update(verify(case,args.cli.resolve(),listing,folder,sim/'build/bio_sim',
                                  designs,(args.yosys,args.abc)))
        except (ValueError, OSError, subprocess.SubprocessError) as e:
            row['error']=str(e)
        print(case.name,row,flush=True)
        (out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
    if not args.observe and any(not r.get('matched') or 'error' in r for r in results.values()):
        sys.exit('See results.json for every failed obligation')


if __name__=='__main__':
    main()
