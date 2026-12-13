"""Measure scheduled arithmetic separately from the combinational and strict-time variants."""
import argparse
import json
import os
from pathlib import Path
import sys
from assess import HERE, ROOT, oracle, run

def measure(name,cli,work,dest,model=oracle,listings=HERE/'listings',group="final"):
    dest.mkdir(parents=True)
    listing=listings/f'{name}.dis'
    cfg=dest/'project.toml'
    cfg.write_text((work/group/name/'sample.toml').read_text()+'word_implementation="shared"\n')
    result={}
    def stage(label,cmd,budget,cwd=dest):
        result[label]=run(cwd,label,cmd,budget)
        (dest/'results.json').write_text(json.dumps(result,indent=2)+'\n')
        return result[label]['status']=='PASS'
    deploy=dest/'deployment'
    if not stage('deploy',[cli,'deploy',listing,'-c',cfg,'--board','ulx3s-85','-o',deploy],120):return
    plan=json.loads((deploy/'schedule.json').read_bytes())
    result['schedule']={k:plan[k] for k in ('operator_clocks','minimum_strobe_spacing','temporary_words','project_period','operators')}
    core=deploy/'core.sv'
    if stage('compile',['verilator','--cc','--exe','--build','-j','2','-Wno-fatal','--top-module','bio_sampled','--Mdir','obj',core,HERE/'sample_driver.cpp'],120):
        samples=dest/'samples.txt'
        with samples.open('w') as f:
            f.writelines(f'{x:x} {d:x} {e:x}\n' for x,d,e in model.evaluate(name,model.samples(name,20261214)))
        stage('finite',[dest/'obj/Vbio_sampled',samples,str(plan['minimum_strobe_spacing'])],90)
    board=deploy/'ulx3s-85'
    stage('fpga',['bash','build.sh'],180,board)
    if (board/'route.json').is_file():
        stats=json.loads((board/'route.json').read_bytes())
        result['fmax_mhz']=stats['fmax']
        result['resources']={k:v['used'] for k,v in stats['utilization'].items()}
    stage('partition',[sys.executable,ROOT/'tests/timing/word_schedule/prove.py',os.environ['BIO2RTL_PROOF_YOSYS'],work/group/name/'portable/core.sv',deploy,dest/'partition'],180)
    mapped=dest/'asic'
    if stage('asic',[cli,'build',listing,'-c',cfg,'--build-dir',mapped],180):
        r=json.loads((mapped/'sampled_proof.json').read_bytes())
        result['cells']={k:r[k] for k in ('total_cells','area_um2','by_type')}
    (dest/'results.json').write_text(json.dumps(result,indent=2)+'\n')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('cli','work','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    for n in ['dual_lane_nonlinear_filter_long','dual_lane_nonlinear_filter']:
        measure(n,a.cli,a.work,a.out/n)
