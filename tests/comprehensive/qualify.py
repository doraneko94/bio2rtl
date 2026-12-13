"""Independent timing/startup evidence and Xschem connectivity for assessed listings."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys
from assess import HERE, ROOT, run

def qualify(source,args,listings=HERE/'listings',shared=False):
    name=source.name
    dest=args.out/name
    dest.mkdir(parents=True)
    listing=listings/f'{name}.dis'
    cfg=(source/'timing.toml').read_text()+'sampled_divider_restart=true\n'
    result={}
    def attempt(label,cmd,cwd=dest,limit=180):
        rec=run(cwd,label,cmd,limit)
        if rec['status']=='FAIL' and 'unsupported' in ' '.join(rec.get('reason',[])).lower():
            rec['status']='UNSUPPORTED'
        result[label]=rec
        (dest/'proofs.json').write_text(json.dumps(result,indent=2)+'\n')
        return rec['status']=='PASS'
    if (source/'asic/sampled_proof.json').exists():
        xs=(source/'asic/xschem').resolve()
        if attempt('symbols',['bash',ROOT/'examples/prepare_demo_xschem.sh',xs]):
            sheet=xs/'labelled'/(name+'_core.sch')
            if not sheet.is_file(): sheet=xs/(name+'_core.sch')
            if attempt('netlist',['xschem','-n','-q','-x','-o',dest,'--rcfile','xschemrc.bio2rtl',sheet],xs):
                attempt('connectivity',[sys.executable,ROOT/'tests/practical/xschem.py',source/'asic/spice'/f'{name}_core.spice',dest/f'{name}_core.spice'])
    typed=[('timing',cfg)]
    if shared or 'nonlinear' in name:
        typed.append(('shared',cfg+'word_implementation="shared"\n'))
    for kind,toml in typed:
        project=dest/(kind+'.toml')
        project.write_text(toml)
        mapped=dest/(kind+'-map')
        if attempt(kind+'_map',[args.cli,'build',listing,'-c',project,'--build-dir',mapped],limit=180):
            proof=json.loads((mapped/'sampled_proof.json').read_bytes())
            period=proof['period_clocks']
            result[kind+'_sizing']={k:proof.get(k) for k in ('by_type','total_cells','area_um2','period_clocks','stored_bits','shared','synthesis_seconds','map_seconds','mapped_proof_seconds')}
            evidence=dest/(kind+'-evidence')
            if attempt(kind+'_evidence',['bash',ROOT/'tests/timing/prepare_snapped.sh',listing,mapped,str(period),args.sim,args.projection,args.cli,evidence],limit=240):
                out=dest/(kind+'-deploy')
                if attempt(kind+'_deploy',[args.cli,'deploy',listing,'-c',project,'--timing-evidence',evidence,'--formal-yosys',os.environ['BIO2RTL_PROOF_YOSYS'],'-o',out],limit=180):
                    report=json.loads((out/'report.json').read_bytes())
                    result[kind+'_contract']={k:report.get(k) for k in ('levels','startup','back_at_wait_by_aclk_after_tick','period','mode')}
                    if kind=='shared' and (source/'portable/ulx3s-85').is_dir():
                        attempt('shared_fpga',[sys.executable,ROOT/'tests/timing/shared_time/board.py',out/'core.sv',source/'portable/ulx3s-85',dest/'shared-board'],limit=350)
    (dest/'proofs.json').write_text(json.dumps(result,indent=2)+'\n')
    print(name, {k:v['status'] for k,v in result.items() if 'status' in v},flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('cli','sim','projection','assessed','out'): p.add_argument(key,type=lambda s:Path(s).resolve())
    p.add_argument('--jobs',type=int,default=2)
    p.add_argument('names',nargs='*')
    a=p.parse_args()
    with ThreadPoolExecutor(max_workers=a.jobs) as pool:
        list(pool.map(lambda d:qualify(d,a),[a.assessed/n for n in a.names] or sorted(f.parent for f in a.assessed.glob('*/sample.toml'))))
