"""Reject unsupported control flow, an oversized image, and absent timing evidence."""
import argparse
from pathlib import Path
import json
import sys
from assess import HERE, ROOT, run

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('cli','sim','assessed','out'):p.add_argument(key,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    a.out.mkdir(parents=True)
    cfg=a.assessed/'programmable_reload_timer/timing.toml'
    valid=HERE/'listings/programmable_reload_timer.dis'
    images={'missing_evidence':valid,'live_polling':ROOT/'examples/i2c_gpio_2bit/i2c-gpio-hw.dis'}
    for n,assembly in {
            'oversize':'.rept 1024\naddi x1,x1,1\n.endr\nbeq x0,x0,_start',
            'indirect':'mv x1,x21\njalr x0,0(x1)',
            'poll_without_wait':'mv x1,x21\nandi x1,x1,1\nbeqz x1,_start\nmv x22,x1\nbeq x0,x0,_start'}.items():
        d=a.out/n
        d.mkdir()
        s=d/'program.S'
        s.write_text('.text\n.option norvc\n.global _start\n_start:\n'+assembly+'\n')
        res=run(d,'link',[sys.executable,ROOT/'examples/assemble_bio.py',s,a.sim,d/'image'])
        assert res['status']=='PASS',res
        images[n]=d/'image/program.dis'
    results={}
    for n,f in images.items():
        d=a.out/n;d.mkdir(exist_ok=True)
        project=d/'project.toml'
        project.write_text(cfg.read_text().replace('program="programmable_reload_timer.dis"',f'program="{f.name}"'))
        cmd=[a.cli,'deploy',f,'-c',project,'-o','out']
        if n in ('indirect','poll_without_wait','live_polling'):
            cmd=[a.cli,'build',f,'-c',project,'--build-dir',d/'mapped']
        if n=='oversize':cmd=[a.cli,'check',f]
        res=run(d,'reject',cmd,45)
        if 'does not match input' in str(res):
            raise ValueError('configuration does not identify the tested image')
        diagnostics=(d/'reject.log').read_text().splitlines()
        res['diagnostics']=[x for x in diagnostics if 'UNSUPPORTED' in x or 'ERROR:' in x]
        results[n]=res
        if res['status']=='PASS':raise ValueError((n,'unexpected successful deploy'))
    (a.out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
