"""Exercise the explicit sample contract on the unchanged 12 and three reserve listings."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from shutil import which
from pathlib import Path

from reference import WIDTH
from targets import compare, run


def evaluate(cli, root, name, width):
    here = Path(__file__).resolve().parent
    listing = here / 'listings' / (name+'.dis')
    folder = root / name
    folder.mkdir(parents=True)
    template = (here.parents[2]/'docs/sample-deployment/position.toml').read_text()
    pins = [f'{{name="PAD{i}",gpio={i}}}' for i in [*range(8),*range(16,16+width)]]
    settings = template[:template.index('io=[')] + 'io=[' + ',\n'.join(pins) + ']\n' + template[template.index('[clock]'):]
    settings = settings.replace('position',name)
    (folder/'project.toml').write_text(settings)
    (folder/'strict.toml').write_text(settings.replace('sample-equivalent','timing-equivalent'))
    result = {}
    result['spec'] = run(folder,'selection',[cli,'spec',listing,'-o','spec'],90)
    result['strict'] = run(folder,'strict',[cli,'deploy',listing,'-c','strict.toml','-o','strict'])
    assert result['strict']['status']=='FAIL' and 'independent timing proof' in (folder/'strict.log').read_text()
    result['deploy'] = run(folder,'portable',[cli,'deploy',listing,'-c','project.toml','-o','portable','--board','ulx3s-85'])
    if result['deploy']['status'] == 'PASS':
        core=folder/'portable/core.sv'
        result['samples']=compare(folder,name,core)
        board = folder/'portable/ulx3s-85'
        result['ulx3s']=run(board,'tools',['bash','build.sh'],120)
        if (board/'route.json').exists():
            report=json.loads((board/'route.json').read_bytes())
            result['routed_mhz']=report['fmax']
    result['tr1um']=run(folder,'tr1um',[cli,'build',listing,'-c','project.toml','--build-dir','tr1um'],60)
    proof=folder/'tr1um/sampled_proof.json'
    if proof.exists():
        data=json.loads(proof.read_bytes())
        result['mapped']={k:data[k] for k in ('total_cells','area_um2','status','scope')}
    if result['spec']['status']=='PASS' and result['deploy']['status']=='PASS':
        checker=here.parent/'circuits/prove_architecture.py'
        result['induction']=run(folder,'induction',['python3',checker,os.environ.get('BIO2RTL_PROOF_YOSYS') or which('yosys') or 'yosys','spec','--functional','--sample-rtl',core],150)
        if result['induction']['status']=='FAIL' and 'ProofTimeout:' in (folder/'induction.log').read_text():
            result['induction']['status']='TIMEOUT'
    (folder/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    print(name, {k:v.get('status') for k,v in result.items() if 'status' in v},flush=True)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('cli',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    with ThreadPoolExecutor(max_workers=2) as pool:
        jobs=[pool.submit(evaluate,a.cli.resolve(),a.out.resolve(),n,w) for n,w in WIDTH.items()]
        for job in jobs: job.result()
