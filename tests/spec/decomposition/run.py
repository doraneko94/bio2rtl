"""Evaluate the frozen manifest. A product with open timing stays unqualified."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
from freeze import HERE, digest
sys.path.insert(0, str(HERE.parent / "generality"))
from evaluate import analyze, differential

def main():
    p=argparse.ArgumentParser()
    p.add_argument('cli',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('--cpu-paths',action='store_true')
    p.add_argument("--suite",type=Path,default=HERE)
    args=p.parse_args()
    suite=args.suite.resolve()
    dest=args.out.resolve()
    cli=args.cli.resolve()
    manifest=json.loads((suite/'manifest.json').read_text())
    (dest/'run-identity.json').write_text(json.dumps({
        'cli_sha256':digest(cli),'reference_recognizer_commit':manifest['recognizer'],
        'cpu_paths_requested':args.cpu_paths,'inputs_manifest_sha256':digest(suite/'manifest.json')
    },indent=2)+'\n')
    assert digest(suite/'expected.json')==manifest['expectations_sha256']
    assert digest(suite/'applications.c')==manifest['source_sha256']
    rows=[]
    for case, image in zip(json.loads((suite/'expected.json').read_text()),manifest['inputs'],strict=True):
        folder=dest/str(case['id'])
        assert case['id']==image['id'] and digest(folder/'program.bin')==image['machine_sha256']
        assert digest(folder/'program.dis')==image['listing_sha256']
        r,c,row=analyze(cli, folder)
        assert r['machine_sha256']==image['machine_sha256']
        row.update(id=case['id'], purpose=case['purpose'],graph=r['functions']['features'],
                   connections=r['functions']['connections'],physical=r['physical_test'],
                   native_sample_checks=None)
        if c:
            row['native_sample_checks']=differential(suite/'applications.c',folder,[f'-DAPP={case["id"]}',case['opt']],c)
        if args.cpu_paths and c:
            subprocess.run([cli,'spec',folder/'program.dis','--cpu-paths','-o',folder/'cpu'],check=True)
            rr=json.loads((folder/'cpu/report.json').read_text())
            row['compiled_paths']={next(iter(cfg['devices'])):cfg['timing']['compiled_update']
                    for cfg in rr['allocation']['configurations'] if cfg.get('timing',{}).get('compiled_update')}
        row['resource_complete']=[{'devices':cfg['devices'],'method':cfg.get('implementation','discrete allocation'),
                'assignments':cfg['assignments'],'price':cfg['price']}
            for cfg in r['allocation']['configurations']
            if cfg['status'] in ('MATCH','CONDITIONAL MATCH','MATCH WITH ADAPTER') and not cfg.get('unassigned')]
        row['report']=f'{case["id"]}/analysis/report.json'
        rows.append(row)
        (dest/'observations.json').write_text(json.dumps(rows,indent=2)+'\n')
        print(row['id'], row['features'],row['native_sample_checks'],row['conditional'],flush=True)
if __name__=='__main__':
    main()
