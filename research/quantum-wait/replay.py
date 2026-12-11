"""Exercise positive forward progress using the upstream APB simulator and official post-link checker."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'tests/spec/selection'))
from quantum import assemble, module

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('bio_sim', 'simulator', 'out'):
        parser.add_argument(arg, type=Path)
    args=parser.parse_args()
    upstream, exe, out = (p.resolve() for p in (args.bio_sim, args.simulator, args.out))
    sys.path.insert(0,str(upstream/'sw'))
    checker=module('official_checker',upstream/'sw/bio_errata_check.py')
    source=(ROOT/'tests/spec/selection/explicit_wait.S').read_text()
    records=[]
    for name in ('original','control','relocated','successor','fifo_wait','fifo_control'):
        s=source
        if name=='relocated':
            s=s.replace('again:', 'addi x0,x0,0\nagain:')
        if name=='successor':
            s=s.replace('addi x6,x21,0','addi x8,x0,1\n    addi x6,x21,0')
        if name.startswith('fifo'):
            # Dedicated core/FIFO0. Return a host-supplied nonce plus one only after the wait.
            s='.text\n.option norvc\n.global _start\n_start:\naddi x5,x16,0\naddi x20,x0,0\naddi x7,x20,0\naddi x16,x5,1\npark: jal x0,park\n'
        if 'control' in name:
            s=s.replace('addi x7,x20,0','addi x7,x0,0')
        directory=out/name
        directory.mkdir(parents=True,exist_ok=True)
        code=assemble(directory,s)
        assert not checker.scan_linked_code(code,len(code))
        for q in (254,255,256,257,258):
            commands=[dict(cmd='load',core=0,bin=str(directory/'code.bin')),dict(cmd='poke',name='sfr_config',value=0),
                      dict(cmd='clock',core=0,style='fixed',div_int=q,div_frac=0),
                      dict(cmd='monitor',signal='gpio_out',bit=12),
                      dict(cmd='start',cores=[0],restart=True,clkdiv_restart=True)]
            if name.startswith('fifo'):
                commands += [dict(cmd='fifo_write',bank=0,value=73),dict(cmd='run',cycles=131072),
                             dict(cmd='fifo_drain',bank=0)]
            else:
                commands += [dict(cmd='inject',events=[dict(cycle=i*4096,pin=0,value=i%2) for i in range(1,32)]),
                             dict(cmd='run',cycles=131072)]
            config=directory/f'q{q}.json'
            config.write_text(json.dumps(dict(fclk_mhz=350,commands=commands)))
            log=subprocess.check_output([exe,config],cwd=directory,text=True)
            (directory/f'q{q}.log').write_text(log)
            records.append(dict(program=name,q=q,gpio_transitions=len(re.findall(r'\[mon\].*gpio_out\[12\]',log)),
                                fifo= [int(x,16) for x in re.findall(r'\[fifo_drain\].*?0x([a-fA-F0-9]+)',log)]))
    (out/'observations.json').write_text(json.dumps(records,indent=2)+'\n')
if __name__=='__main__':
    main()
