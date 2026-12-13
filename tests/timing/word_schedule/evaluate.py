"""Build word datapaths from listings, time each external tool, and retain failure evidence."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from time import monotonic

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[2]
CASES={'mixer':ROOT/'tests/spec/acceptance/listings/mixer.dis',
       'filter':ROOT/'docs/semiconductor-selection/filter/program.dis',
       **{n:HERE/'listings'/(n+'.dis') for n in ('scramble','alternator','channels')}}


def project(folder,name,kind,period):
    folder.mkdir(parents=True,exist_ok=True)
    image=CASES[name].read_bytes()
    (folder/'program.dis').write_bytes(image)
    pins=[*range(8),*([8] if name=='filter' else range(16,32))]
    io=',\n'.join(f'{{name="PAD{i}",gpio={i}}}' for i in pins)
    # The default spelling is also accepted by the frozen baseline executable.
    selection='' if kind=='combinational' else f'word_implementation="{kind}"\n'
    (folder/'project.toml').write_text(f'''schema="bio2rtl-project-v1.1"
name="{name}"
program="program.dis"
io=[{io}]
[clock]
mode="sample-equivalent"
source="time_ref"
[timing]
{selection}quantum_sampled=true
quantum_divider_raw={period<<16}
bio_clock_hz=25000000
gpio_sync_bypass_mask=0
tolerance_ps=0
''')


def run(directory,label,command,limit,cwd=None):
    start=monotonic()
    with (directory/(label+'.log')).open('w') as f:
        proc=subprocess.Popen(['timeout','-k','3',str(limit),*command],cwd=cwd or directory,stdout=f,stderr=f)
        _,status,usage=os.wait4(proc.pid,0)
        proc.returncode=os.waitstatus_to_exitcode(status)
    return dict(status='PASS' if proc.returncode==0 else 'TIMEOUT' if proc.returncode==124 else 'ERROR',
                exit_code=proc.returncode,seconds=round(monotonic()-start,3),peak_rss_kib=usage.ru_maxrss)


def evaluate(cli,name,kind,root,targets):
    directory=(root/name/kind).resolve()
    project(directory,name,kind,16384)
    args=[directory/'program.dis','-c',directory/'project.toml']
    stages={}
    def measure(key,cmd,limit,cwd=None):
        stages[key]=run(directory,key,cmd,limit,cwd)
        (directory/'measurements.json').write_text(json.dumps(stages,indent=2)+'\n')
        return stages[key]['status']=='PASS'
    if not measure('deploy',[cli,'deploy',*args,'--board','ulx3s-85','-o','deployment'],120):
        return False
    core=directory/'deployment/core.sv'
    yosys=os.getenv('YOSYS','yosys')
    board=directory/'deployment/ulx3s-85'
    if 'fpga' in targets:
        measure('read',[yosys,'-p','read_verilog -sv ../core.sv top.sv; hierarchy -top top; proc; stat'],90,board)
        synth='read_verilog -sv ../core.sv top.sv; synth_ecp5 -top top -json synth.json'
        if measure('synth',[yosys,'-p',synth],120,board) and measure('route',[os.getenv('NEXTPNR_ECP5','nextpnr-ecp5'),'--85k','--package','CABGA381','--speed','6','--seed','1','--json','synth.json','--lpf','pins.lpf','--textcfg','top.config','--report','route.json'],180,board):
            measure('bitstream',[os.getenv('ECPPACK','ecppack'),'top.config','top.bit'],45,board)
    if 'asic' in targets:
        measure('asic',[cli,'build',*args,'--work-dir','asic-work','--build-dir','tr1um'],180)
    if 'finite' in targets and kind=='shared':
        measure('finite',[sys.executable,HERE/'compare.py',name,core.parent,'finite'],300)
    if 'prove' in targets and kind=='shared':
        golden=root/name/'combinational/deployment/core.sv'
        measure('partition',[sys.executable,HERE/'prove.py',os.environ['BIO2RTL_PROOF_YOSYS'],golden.resolve(),core.parent,'proof'],360)

    return all(stage['status']=='PASS' for stage in stages.values())


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('cli',type=Path);p.add_argument('out',type=Path)
    p.add_argument('name',choices=CASES)
    p.add_argument('--kind',choices=('combinational','simplified','shared'),default='shared')
    p.add_argument('--targets',nargs='*',choices=('fpga','asic','finite','prove'),default=['fpga','asic','finite','prove'])
    a=p.parse_args()
    sys.exit(not evaluate(a.cli.resolve(),a.name,a.kind,a.out.resolve(),a.targets))
