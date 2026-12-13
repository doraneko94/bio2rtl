"""Re-export routed schematics from the actual mapped DHIR and compare all cell terminals and aliases."""
import argparse
import json
from pathlib import Path
import shutil
import sys
from assess import ROOT, run

def verify(mapped, dest, frontend):
    dest.mkdir(parents=True)
    work=dest/'build'
    xs=work/'xschem'
    xs.mkdir(parents=True)
    (dest/'technology').symlink_to(ROOT/'technology',target_is_directory=True)
    shutil.copy(mapped/'physical_dhir_v18_stage7.json',work)
    shutil.copy(mapped/'xschem/xschemrc.bio2rtl',xs)
    result={}
    for label,cmd,cwd in [
            ('route',[frontend,'route-core',dest],dest),
            ('symbols',['bash',ROOT/'examples/prepare_demo_xschem.sh',xs],dest),
        ]:
        result[label]=run(cwd,label,cmd,90)
        if result[label]['status']!='PASS':return result
    core=next(xs.glob('*_core.sch')).stem
    view=xs/'labelled'/(core+'.sch')
    sheet=view if view.is_file() else xs/(core+'.sch')
    result['sheet']=str(sheet.relative_to(xs))
    result['emit']=run(xs,'spice',['xschem','-n','-q','-x','-o',dest,'--rcfile','xschemrc.bio2rtl',sheet],90)
    routed=dest/(core+'.spice')
    if result['emit']['status']=='PASS' and routed.is_file():
        result['compare']=run(dest,'compare',[sys.executable,ROOT/'tests/practical/xschem.py',mapped/'spice'/(core+'.spice'),routed],90)
        if result['compare']['status']=='PASS':
            result.update(json.loads((dest/'compare.log').read_text()))
    return result

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('frontend','work','out'):p.add_argument(key,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    summary={}
    for group in ('ship','shared','final','holdout','final-proofs'):
        for source in sorted((a.work/group).glob('*')):
            name=source.name
            mapped=source/('shared-map' if group=='final-proofs' else 'asic')
            if name in summary or not (mapped/'sampled_proof.json').exists():continue
            summary[name]=verify(mapped,a.out/name,a.frontend)
            print(name,{k:v.get('status') for k,v in summary[name].items() if isinstance(v,dict)},flush=True)
            (a.out/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
