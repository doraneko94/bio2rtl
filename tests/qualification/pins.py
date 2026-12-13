"""Reconstruct each physical port directly from numbered assignments. Compare settled DATA and fixed OE."""
import argparse
import json
import os
import sys
from pathlib import Path
import model
import unseen
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'comprehensive'))
from assess import run, oracle, holdout

def compare(report, suite, out, mutation=None):
    r=json.loads(report.read_bytes())
    out.mkdir(parents=True)
    c=next(c for c in r['allocation']['configurations'] if c.get('transfer') and set(c['transfer'])&{'Reload','Compare'})
    name=report.parents[1].name if report.parent.name=='spec' else report.parent.name
    transfer=next(iter(c['transfer'].values()))
    reset=1<<transfer['reset']
    asserted=reset if transfer['active_high'] else 0
    released=reset^asserted
    # Explicitly establish a known reset level and initialize any unresettable serial store.
    prefix=[released,asserted,asserted]
    for key in ['left','right']:
        bus=transfer.get(key)
        if isinstance(bus,dict):
            for _ in range(bus['width']):
                prefix.extend([asserted,asserted|(1<<bus['shift'])])
            prefix.extend([asserted,asserted|(1<<bus['store']),asserted])
    prefix.extend([asserted,released])
    # Set data and reset first, then raise clocks on distinct acquisitions.
    # SAMPLE precedes LATCH and LATCH precedes SHIFT when expanding a request;
    # each intermediate word is also evaluated by the independent BIO oracle.
    clocks=[1<<transfer['clk']]
    for key in ['left','right']:
        bus=transfer.get(key)
        if isinstance(bus,dict): clocks.extend([1<<bus['store'],1<<bus['shift']])
    def settled():
        previous=0
        for word in [*prefix,*suite.samples(name)]:
            rises=(~previous)&word&sum(clocks)
            held=word&~rises
            yield held
            for clock in clocks:
                if rises&clock:
                    held|=clock
                    yield held
            previous=word
    rows=list(suite.evaluate(name,settled()))
    (out/'rows.hex').write_text(''.join(f'{x:08x}{d:08x}{oe:08x}\n' for x,d,oe in rows))
    _,start,width=suite.PINS[name]
    expected_oe=((1<<width)-1)<<start
    signals=set()
    instances=[]
    for i,unit in enumerate(c['assignments']):
        pins=unit['pins'].copy()
        if mutation: mutation(i,unit['device'],pins)
        def port(k,v):
            if v=='NC': return ''
            if v=='3V3': return "1'b1"
            if v=='GND': return "1'b0"
            if v.startswith('GPIO'):
                n=int(v[4:])
                return f'pads[{n}]' if expected_oe>>n&1 else f'x[{n}]'
            assert v.isidentifier(),v
            signals.add(v)
            return v
        assert set(map(int,pins))==set(range(1,len(pins)+1))
        bindings=','.join(f'.p{k}({port(k,v)})' for k,v in pins.items())
        instances.append(f'{unit["device"]} U{i}({bindings});')
    text=['module tb;', 'reg [31:0] x; wire [31:0] pads;',
          *[f'wire {s};' for s in sorted(signals)],*instances,
          f'reg [95:0] v[0:{len(rows)-1}];integer i;',
          'initial begin $readmemh("rows.hex",v);',
          f'for(i=0;i<{len(rows)};i=i+1) begin x=v[i][95:64]; #10;',
          f'if(i>=2 && (v[i][31:0]!==32\'h{expected_oe:x} || (pads & v[i][31:0])!==v[i][63:32])) $fatal(1,"sample %0d DATA %h expected %h",i,pads,v[i][63:32]);',
          'end $finish; end endmodule']
    (out/'tb.sv').write_text('\n'.join(text))
    cmd=[os.getenv('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'):cmd+=['-B',os.environ['IVERILOG_BASE']]
    res=run(out,'compile',[*cmd,'-g2012','-s','tb','-o','net.vvp','tb.sv',HERE/'packages.v'],30)
    if res['status']=='PASS': res=run(out,'compare',[os.getenv('VVP','vvp'),'net.vvp'],90)
    return dict(**res,observations=len(rows)-2,devices=c['devices'],assumed_three_volt_timing='UNKNOWN')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('report',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    name=a.report.parents[1].name if a.report.parent.name=='spec' else a.report.parent.name
    suite=next(s for s in [model,unseen,oracle,holdout] if name in s.PINS)
    result=compare(a.report,suite,a.out.resolve())
    print(json.dumps(result,indent=2))
    sys.exit(result['status']!='PASS')
