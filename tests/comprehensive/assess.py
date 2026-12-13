"""Measure independent machine, report, RTL, FPGA and mapped-cell stages in fresh directories."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sys
from concurrent.futures import ThreadPoolExecutor
from xml.etree import ElementTree

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
def module(name, path):
    spec = importlib.util.spec_from_file_location(name,path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod

oracle = module('qa_model', HERE/'reference.py')
# The old acceptance driver also has a module called reference.
sys.modules['reference'] = oracle
holdout = module('qa_holdout', HERE/'holdout.py')
del sys.modules['reference']
sys.path.insert(0,str(ROOT/'tests/spec/acceptance'))
from targets import run

def official(folder, image, rows, period, simulator, phase):
    # Each external word is applied half a Quantum ahead of the next sample.
    # The official APB standalone model accepts the resolved external pad stimulus.
    events = []
    previous = 0
    for i,(word,_,_) in enumerate(rows):
        changed=word ^ previous
        while changed:
            bit=(changed & -changed).bit_length()-1
            events.append(dict(cycle=i*period+phase,pin=bit,value=(word>>bit)&1))
            changed &= changed-1
        previous=word
    cycles=(len(rows)+2)*period
    job=dict(fclk_mhz=25,commands=[
        dict(cmd='load',core=0,bin=str(image)),
        dict(cmd='clock',core=0,style='fixed',div_int=period,div_frac=0),
        dict(cmd='poke',name='sfr_config',value=0),
        *[dict(cmd='monitor',signal=n) for n in ('gpio_dir','gpio_out')],
        dict(cmd='inject',events=events),dict(cmd='start',cores=[0]),
        dict(cmd='run',cycles=cycles,stop_on_trap=False)])
    path=folder/'apb.json'
    path.write_text(json.dumps(job,separators=(',',':')))
    # Separate monitor stdout and progress stderr; concurrent buffered writes corrupt records.
    res=run(folder,'official',['sh','-c','exec "$1" "$2" 2>apb.stderr','apb',simulator,path],600)
    if res['status']!='PASS': return res
    return grade_publication((folder/'official.log').read_text(), rows, period, phase, res, image)


def grade_publication(log, rows, period, phase, res, image=None):
    """Finite settled-pad check at predetermined deadlines. No publication strobe is observed."""
    cycles=(len(rows)+2)*period
    pins={'gpio_out':0,'gpio_dir':0}
    lines=log.splitlines()
    if not (0<phase<period and re.search(rf'^\[done\] sim_time = \d+ ps  \({cycles} cycles\)$', log, re.M)
            and re.search(r'^\[selftest\].* -> PASS$',log,re.M)
            and f'[run] up to {cycles} cycles' in lines
            and all(f'[mon] watching {p}' in lines for p in pins)
            and re.search(rf'^\[clock\] core 0 <= fixed div_int={period} div_frac=0 ', log, re.M)):
        return dict(res,status='ERROR',reason='missing or inconsistent monitor, period or run completion')
    if image and f'[load] {image} -> core 0 ({image.stat().st_size//4} words)' not in lines:
        return dict(res,status='ERROR',reason='load record does not match the supplied image')
    pattern=re.compile(r'\[mon\] cyc=(\d+) \(\d+ ps\)\s+(gpio_out|gpio_dir): 0x([0-9a-fA-F]{8}) -> 0x([0-9a-fA-F]{8})')
    transitions=[]
    previous=pins.copy()
    last=-1
    for line in lines:
        if not line.startswith('[mon]') or line in ('[mon] watching gpio_dir','[mon] watching gpio_out'):
            continue
        m=pattern.fullmatch(line)
        if not m: return dict(res,status='ERROR',reason='malformed monitor row')
        t,key,old,new=m.groups()
        if not last<=int(t)<cycles or int(old,16)!=previous[key]:
            return dict(res,status='ERROR',reason='discontinuous monitor history')
        last=int(t)
        previous[key]=int(new,16)
        transitions.append((last,key,new))
    changes=iter(transitions)
    edge=next(changes,None)
    for i,(_,d,oe) in enumerate(rows):
        # The supplied word is read after release (i+1). Its publication can
        # follow the next external stimulus but must precede the next release.
        while edge and int(edge[0]) < (i+2)*period:
            pins[edge[1]]=int(edge[2],16)
            edge=next(changes,None)
        if pins['gpio_out']&oe != d or pins['gpio_dir']!=oe:
            return dict(res,status='FAIL',sample=i,expected=[d,oe],actual=pins.copy())
    return dict(res,samples=len(rows),period=period,phase=phase,scope='settled DATA/OE before each next release; write strobes and intermediate timing unobserved')

def sampled(folder, rtl, rows, name='rtl'):
    path=folder/(name+'-tb.sv')
    memory=folder/'vectors.hex'
    memory.write_text(''.join(f'{x:08x}{d:08x}{e:08x}\n' for x,d,e in rows))
    path.write_text(f"""module tb;
reg clk=0, rst=1; reg [31:0] x=0;
wire [31:0] d,oe;
reg [95:0] v[0:{len(rows)-1}];
bio_sampled dut(clk,rst,1'b1,x,d,oe);
task step; begin #2;clk=1;#2;clk=0;end endtask
integer i;
initial begin
  $readmemh("vectors.hex", v);
  step; rst=0;
  for(i=0;i<={len(rows)};i=i+1) begin
    x=(i<{len(rows)})?v[i][95:64]:0; step;
    if(i>0 && (oe!==v[i-1][31:0] || (d & oe)!==v[i-1][63:32]))
      $fatal(1,"row %d data %h oe %h expected %h", i-1,d,oe,v[i-1][63:0]);
  end
  $finish;
end
endmodule
""")
    iv=[os.getenv('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'): iv+=['-B',os.environ['IVERILOG_BASE']]
    result=run(folder,name+'-compile',[*iv,'-g2012','-s','tb','-o',name+'.vvp',path,rtl],90)
    return run(folder,name+'-compare',[os.getenv('VVP','vvp'),name+'.vvp'],120) if result['status']=='PASS' else result

def evaluate(name,args,model=None,listings=HERE/'listings'):
    folder=args.out/name
    folder.mkdir(parents=True)
    if model is None:
        model=oracle if name in oracle.PINS else holdout
    rows=list(model.evaluate(name,model.samples(name,args.seed)))
    listing=listings/(name+'.dis')
    image=listing.with_suffix('.bin')
    bits,first,width=model.PINS[name]
    q=16384 if image.stat().st_size>2048 else 512
    template=(ROOT/'docs/sample-deployment/position.toml').read_text()
    pads=sorted(set(range(bits))|set(range(first,first+width)))
    cfg=template[:template.index('io=[')]+'io=['+','.join(f'{{name="PAD{i}",gpio={i}}}' for i in pads)+']\n'+template[template.index('[clock]'):]
    cfg=cfg.replace('position',name).replace('1073741824',str(q<<16))
    for mode in ('sample','timing','cycle'):
        (folder/(mode+'.toml')).write_text(cfg.replace('sample-equivalent',mode+'-equivalent'))
    rec=dict(bytes=image.stat().st_size,sha256=hashlib.sha256(image.read_bytes()).hexdigest(),seed=args.seed,trace=model.digest(rows),samples=len(rows))
    def stage(key,argv,limit):
        res=run(folder,key,argv,limit)
        if res['status']=='FAIL' and any('ProofTimeout' in s for s in res.get('reason',[])):
            res['status']='TIMEOUT'
        if res['status']=='FAIL' and any('UNSUPPORTED' in s.upper() for s in res.get('reason',[])):
            res['status']='UNSUPPORTED'
        rec[key]=res
        return res['status']=='PASS'
    def save():
        (folder/'result.json').write_text(json.dumps(rec,indent=2)+'\n')
    if stage('spec',[args.cli,'spec',listing,'--emit-models','-o','spec'],120):
        r=json.loads((folder/'spec/report.json').read_text())
        sel=r['semiconductor_selection']
        ElementTree.parse(folder/'spec/architecture.svg')
        assert r['machine_sha256']==rec['sha256'] and (folder/'spec/report.html').is_file()
        rec['selection']={'requirements':sel['requirements'],'specialist_ics':sel['specialist_ics'],
                          'mcu':[{k:p.get(k) for k in ('part','status','preferred','reason')} for p in sel['microcontrollers']],
                          'features':r['functions']['features']}
    save()
    if stage('deploy',[args.cli,'deploy',listing,'-c','sample.toml','-o','portable','--board','ulx3s-85'],120):
        rec['rtl_reference']=sampled(folder,folder/'portable/core.sv',rows)
        board=folder/'portable/ulx3s-85'
        if board.is_dir():
            rec['fpga']=run(board,'fpga',['bash','build.sh'],180)
            if (board/'route.json').exists():
                route=json.loads((board/'route.json').read_text())
                rec['fpga'].update(resources={k:v['used'] for k,v in route['utilization'].items()},fmax=route['fmax'])
            bit=next(board.glob('*.bit'),None)
            if bit: rec['fpga']['bit_sha256']=hashlib.sha256(bit.read_bytes()).hexdigest()
    elif (folder/'spec/sampled-circuits.sv').exists():
        rec['spec_rtl_reference']=sampled(folder,folder/'spec/sampled-circuits.sv',rows)
    save()
    if stage('asic',[args.cli,'build',listing,'-c','sample.toml','--build-dir','asic'],150):
        proof=folder/'asic/sampled_proof.json'
        if proof.exists():
            data=json.loads(proof.read_text())
            rec['asic'].update({k:data.get(k) for k in ('total_cells','area_um2','status','scope')})
    stage('missing_evidence',[args.cli,'deploy',listing,'-c','timing.toml','-o','strict'],60)
    stage('cycle',[args.cli,'deploy',listing,'-c','cycle.toml','-o','cycle'],60)
    save()
    if (folder/'portable/core.sv').exists():
        stage('induction',[sys.executable,ROOT/'tests/spec/circuits/prove_architecture.py',os.environ['BIO2RTL_PROOF_YOSYS'],'spec','--functional','--sample-rtl','portable/core.sv'],150)
    if rec['deploy']['status']!='PASS':
        stage('portable_only',[args.cli,'deploy',listing,'-c','sample.toml','-o','portable-only'],120)
    rec['official']=official(folder,image,rows,q,args.sim,q//2)
    save()
    print(name, {k:v.get('status') for k,v in rec.items() if isinstance(v,dict) and 'status' in v},flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('cli','sim','out'): p.add_argument(arg,type=lambda s:Path(s).resolve())
    p.add_argument('names',nargs='*')
    p.add_argument('--seed',type=int,default=20261213)
    p.add_argument('--jobs',type=int,default=2)
    a=p.parse_args()
    with ThreadPoolExecutor(max_workers=a.jobs) as pool:
        list(pool.map(lambda name:evaluate(name,a),a.names or list(oracle.PINS)))
