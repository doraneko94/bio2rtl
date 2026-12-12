"""Rewire independent physical package models from the numbered report; replay the frozen contract."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from reference import BUS, TOTAL, CASES, scatter

HERE=Path(__file__).resolve().parent
parser=argparse.ArgumentParser()
parser.add_argument('reports',type=Path)
parser.add_argument('out',type=Path)
parser.add_argument('--header',type=Path,help='also check the USB-safe integrator report.json')
args=parser.parse_args()
args.out.mkdir(parents=True,exist_ok=True)
results={}

def harness(name,cfg,mutation=None):
    header = name == 'fixtures/usb_integrator'
    v=json.loads((HERE/name/'vectors.json').read_bytes())
    if header: name=CASES[1]
    m=v['oe']
    stmts=['module fixture; reg [31:0] drive; wire [31:0] sensed;']
    def wire(value):
        if value.startswith('GPIO'):
            pin=int(value[4:])
            return ('sensed' if m>>pin&1 else 'drive')+f'[{pin}]'
        return {'GND':"1'b0",'3V3':"1'b1",'NC':''}.get(value,value)
    for index,p in enumerate(cfg['assignments']):
        nets={int(k):n for k,n in p['pins'].items()}
        if mutation and index==mutation[0]:
            for k,n in mutation[1].items(): nets[k]=n
        assert set(nets)==set(range(1,max(nets)+1))
        stmts.append(f'{p["device"]} u{index}('+','.join(wire(nets[k]) for k in sorted(nets))+');')
    stmts+=['integer a,b,k,highs; reg [7:0] residue; reg [8:0] sum;','initial begin drive=0; #2; drive=4; #2; drive=0; #2;']
    previous=0
    for i,(word,expected) in enumerate(zip(v['input'],v['expected_data'])):
        # Establish asynchronous data setup before the physical clock. The
        # intermediate level is within one sample and is never a second update.
        clocks=(4|8|4096) if name==CASES[2] else 2
        rising=word & ~previous & clocks
        if rising: stmts.append(f"drive=32'h{word & ~rising:08x}; #2;")
        stmts.append(f"drive=32'h{word:08x}; #2;")
        previous=word
        # No defined serial pad before all three banks have received training.
        if name!=CASES[2] or i>=30:
            stmts.append(f"if ((sensed & 32'h{m:x}) !== 32'h{expected:x}) $fatal(1,\"vector {i}\");")
    data='{'+','.join('a['+str(BUS.index(i))+']' if i in BUS else "1'b0" for i in reversed(range(32)))+'}'
    data_b=data.replace('a[','b[')
    if name==CASES[0]:
        stmts+=['for (a=0;a<256;a=a+1) begin drive=0; #2; highs=0; residue=0;',
                f'for (k=0;k<256;k=k+1) begin drive={data}|4; #2; drive[1]=1; #2;',
                'sum=residue+a; residue=sum[7:0]; if(sensed[3]!==sum[8]) $fatal(1,"carry sequence"); highs=highs+sensed[3]; end',
                'if(highs!=a) $fatal(1,"density"); end']
    if name==CASES[1]:
        total='{'+','.join(f'sensed[{i}]' for i in reversed([3,4,5,12,25,28,13,14] if header else TOTAL))+'}'
        stmts+=['for (a=0;a<256;a=a+1) for (b=0;b<256;b=b+1) begin drive=0; #2;',
                f'drive={data}|4; #2; drive[1]=1; #2; drive={data_b}|4; #2; drive[1]=1; #2;',
                f'if ({total} != (a+b>255?255:a+b)) $fatal(1,"sum %d %d",a,b); end']
    return '\n'.join(stmts+['$finish; end endmodule'])+'\n'

def simulate(n,cfg,change=None):
    src=args.out/'fixture.sv'
    src.write_text(harness(n,cfg,change))
    iv=[os.environ.get('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'):iv+=['-B',os.environ['IVERILOG_BASE']]
    exe=args.out/'fixture'
    subprocess.run(iv+['-g2012','-s','fixture','-o',exe,HERE/'parts.v',src],check=True)
    run=subprocess.run([os.getenv('VVP','vvp'),exe],capture_output=True,text=True,timeout=100)
    if change is None and run.returncode:raise ValueError(run.stdout+run.stderr)
    if change and (run.returncode==0 or 'FATAL' not in run.stdout):raise ValueError('mutation survived')
    return run.stdout.splitlines()[0] if change else 'PASS'

for n in CASES:
    for style in ('program','alternative'):
        r=json.loads((args.reports/n/style/'report.json').read_bytes())
        cfg=next(v for v in r['allocation']['configurations'] if 'transfer' in v)
        assert cfg['status']=='CONDITIONAL MATCH'
        simulate(n,cfg)
        evidence={}
        for i,part in enumerate(cfg['assignments']):
            p=part['pins']
            cases={}
            if part['device']=='CD74HC283E' and p['7']!='GND':cases={'cut carry':{7:'GND'},'exchanged operand bits':{5:p['3'],3:p['5']},'missing high bit':{12:'GND'}}
            if part['device']=='SN74HC157N':cases={'force sum selection':{1:'GND'},'invert choice on bit zero':{2:p['3'],3:p['2']}}
            if part['device']=='SN74HC175N':cases={'missing capture':{9:'GND'}}
            if part['device']=='SN74HC595N':cases={'publish on shift':{12:p['11']}}
            if part['device']=='SN74HC165N':cases={'overwrite while sending':{1:'GND'}}
            for label,change in cases.items(): evidence[label]=simulate(n,cfg,(i,change))
        results[n+'/'+style]=dict(status='PASS',mutations=evidence,exhaustive_updates=65536 if n!=CASES[2] else None,hardware='NOT_TESTED')
if args.header:
    cfg=next(v for v in json.loads(args.header.read_bytes())['allocation']['configurations'] if 'transfer' in v)
    simulate('fixtures/usb_integrator', cfg)
    results['usb_integrator/program']=dict(status='PASS',exhaustive_updates=65536,hardware='NOT_TESTED')
(args.out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
