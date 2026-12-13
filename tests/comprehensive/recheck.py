"""Regenerate each portable core, selection report, mapped cells, and board after fixes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import sys
from assess import HERE, ROOT, oracle, holdout, run
from header_board import build as wide_board
from xml.etree import ElementTree

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def recheck(name,a,model=None,source=None,listings=HERE/'listings',template=None):
    model=model or (oracle if name in oracle.PINS else holdout)
    source=source or a.work/('final' if model is oracle else 'holdout')/name
    dest=a.out/name
    dest.mkdir(parents=True)
    listing=listings/f'{name}.dis'
    cfg=source/'sample.toml'
    stages={}
    def launch(label,cmd,limit=120,cwd=dest):
        r=run(cwd,label,cmd,limit)
        if 'ProofTimeout' in str(r.get('reason','')):r['status']='TIMEOUT'
        stages[label]=r
        (dest/'results.json').write_text(json.dumps(stages,indent=2)+'\n')
        return r['status']=='PASS'
    if not launch('spec',[a.cli,'spec',listing,'--emit-models','-o',dest/'spec']):return
    report=dest/'spec/report.json'
    r=json.loads(report.read_text())
    assert r['machine_sha256']==digest(listing.with_suffix('.bin'))
    ElementTree.parse(dest/'spec/architecture.svg')
    assert (dest/'spec/report.html').stat().st_size
    board=dest/'portable/ulx3s-85'
    if not launch('board_deploy',[a.cli,'deploy',listing,'-c',cfg,'-o',dest/'portable','--board','ulx3s-85']):
        if not launch('portable_deploy',[a.cli,'deploy',listing,'-c',cfg,'-o',dest/'standalone']):return
        core=dest/'standalone/core.sv'
        if 'insufficient header' in str(stages['board_deploy']):
            board=dest/'led-board/ulx3s-85'
            stages['mapped_fpga']=wide_board(core.parent,template or a.work/'final/signed_hysteresis/portable/ulx3s-85',report,board)
    else:
        core=dest/'portable/core.sv'
        launch('mapped_fpga',['bash','build.sh'],180,board)
    stages['sample_core_sha256']=digest(core)
    route=board/'route.json'
    if route.exists():
        stats=json.loads(route.read_text())
        stages['fpga_resources']={k:v['used'] for k,v in stats['utilization'].items()}
        stages['fmax_mhz']=stats['fmax']
    if (board/'top.bit').exists():stages['bit_sha256']=digest(board/'top.bit')
    if launch('compile_samples',['verilator','--cc','--exe','--build','-j','2','-Wno-fatal','--top-module','bio_sampled','--Mdir','obj',core,HERE/'sample_driver.cpp'],125):
        for seed in (20261213,20261214):
            path=dest/f'{seed}.txt'
            rows=list(model.evaluate(name,model.samples(name,seed)))
            with path.open('w') as stream:
                stream.writelines(f'{x:x} {d:x} {oe:x}\n' for x,d,oe in rows)
            launch(f'samples_{seed}',[dest/'obj/Vbio_sampled',path],60)
    launch('induction',[sys.executable,ROOT/'tests/spec/circuits/prove_architecture.py',os.environ['BIO2RTL_PROOF_YOSYS'],dest/'spec','--functional','--sample-rtl',core],150)
    if launch('asic',[a.cli,'build',listing,'-c',cfg,'--build-dir',dest/'asic'],150):
        info=json.loads((dest/'asic/sampled_proof.json').read_bytes())
        stages['mapped_cells']={k:info[k] for k in ['area_um2','by_type','total_cells','mapped_proof_seconds','map_seconds','synthesis_seconds','mapped_verilog_sha256']}
    (dest/'results.json').write_text(json.dumps(stages,indent=2)+'\n')
    print(name,{k:v.get('status') for k,v in stages.items() if isinstance(v,dict) and 'status' in v},flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('cli','work','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    p.add_argument('names',nargs='*')
    p.add_argument('--jobs',type=int,default=2)
    a=p.parse_args()
    with ThreadPoolExecutor(a.jobs) as pool:
        list(pool.map(lambda n:recheck(n,a),a.names or [*oracle.PINS,*holdout.PINS]))
