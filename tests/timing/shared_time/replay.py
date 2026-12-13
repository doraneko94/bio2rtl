"""Compare signed-off or candidate scheduled source with every observed APB pad edge.

Use a short, fixed subset of the previously frozen long-program vectors for the
per-edge trace. The original full functional comparisons remain separate.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'word_schedule'))
from compare import vectors


def run(observer, image, mapped, case, q, out):
    out.mkdir(parents=True,exist_ok=True)
    if (HERE/'listings'/case).exists():
        v=json.loads((HERE/'listings'/case/'vectors.json').read_bytes())
        inputs=v['input']
        expected=[(d<<16,e) for d,e in zip(v['data'],v['oe'])]
    else:
        inputs, data, enable=vectors(case)
        inputs=inputs[:12]
        expected=list(zip(data[:12],[enable]*12))
    vec=out/'input.json'
    vec.write_text(json.dumps(dict(input=inputs,data=[d>>16 for d,_ in expected])))
    trace=out/'trace.json'
    with (out/'host.log').open('w') as log:
        subprocess.run([observer,image,mapped/'sampled_proof.json',vec,trace,str(q),'0'],stdout=log,check=True,timeout=150)
    t=json.loads(trace.read_bytes())
    ticks=[tick for tick in t['ticks'] if tick['aclk']>t['last_divider_reset']]
    if len(ticks)<len(expected)+2:
        raise ValueError('short observer trace')
    missing=next((dict(index=i,aclk=r['aclk'],pc=r['pc'],stage=r['stage']) for i,r in enumerate(ticks[1:len(expected)+2]) if not r['parked']),None)
    mismatch=next((dict(index=i,expected=e,actual=r['stage']) for i,(e,r) in enumerate(zip(expected,ticks[2:])) if list(e)!=r['stage']),None)
    result=dict(q=q, input_count=len(expected),elapsed_aclk=t['end_aclk']-t['origin'],
                first_unparked_processing_tick=missing, first_wrong_staging=mismatch,
                origin=t['origin'],divider_restart=t['last_divider_reset'],first_pc_zero=t['first_pc_zero_operand'],
                first_park=t['first_park'],early_snap=ticks[0], first_processing_snap=ticks[1],
                conditional_timing_proof='SEPARATE',hardware='NOT_TESTED')
    rec=json.loads((mapped/'sampled_proof.json').read_bytes())
    rtl = mapped/'sampled_logic/map/source.v'
    loaded = mapped/'bio_program.bin'
    for source, key in [(rtl, 'source_sha256'), (loaded, 'firmware_sha256')]:
        digest = hashlib.sha256(source.read_bytes()).hexdigest()
        if digest != rec[key]:
            raise ValueError(f'{source.name} does not match the mapping receipt')
        result[key] = digest
    # The APB image can contain additional padding up to the instruction RAM size.
    if not image.read_bytes().startswith(loaded.read_bytes()):
        raise ValueError('APB image does not contain the mapped firmware at address zero')
    result['loaded_ram_sha256'] = hashlib.sha256(image.read_bytes()).hexdigest()
    if rec['period_clocks']==q:
        iv=[os.environ.get('IVERILOG','iverilog')]
        if 'IVERILOG_BASE' in os.environ:iv+=['-B',os.environ['IVERILOG_BASE']]
        subprocess.run([*iv,'-g2012','-s','pads_tb','-o',out/'replay',mapped/'sampled_logic/map/source.v',HERE.parent/'startup/pads_tb.sv'],check=True)
        with (out/'replay.log').open('w') as log:
            rc=subprocess.run([os.environ.get('VVP','vvp'),out/'replay','+edges='+str(trace)+'.edges','+origin='+str(t['origin']),'+restart='+str(t['last_divider_reset'])],stdout=log,timeout=150).returncode
        result['finite_pad_replay']='PASS' if rc==0 else 'FAIL'
    (out/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    return result

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('observer','image','mapped'):p.add_argument(arg,type=Path)
    p.add_argument('case')
    p.add_argument('q',type=int)
    p.add_argument('out',type=Path)
    p.add_argument('--expect-match',action='store_true',help='require every official pad, stage and processing wait to match')
    a=p.parse_args()
    result=run(a.observer.resolve(),a.image.resolve(),a.mapped.resolve(),a.case,a.q,a.out.resolve())
    if a.expect_match and (
        result['first_unparked_processing_tick'] is not None
        or result['first_wrong_staging'] is not None
        or result.get('finite_pad_replay') != 'PASS'
    ):
        raise SystemExit('official trace mismatch; see result.json')
