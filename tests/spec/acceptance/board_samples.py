"""Check a generated board wrapper on stable input bytes, including divider phase and old-Q publication."""
import argparse
import json
import os
from pathlib import Path

from reference import WIDTH, outputs, stimulus
from targets import run


def check(name, deployment, out):
    out.mkdir(parents=True,exist_ok=True)
    report=json.loads((deployment/'report.json').read_bytes())
    board=next(b for b in report['boards'] if b['board']=='ulx3s-85')
    period=board['sample_period_clocks']
    width=WIDTH[name]
    connections=['.clk(clk)', '.reset(reset)'] + [f'.pin{i}(x[{i}])' for i in range(8)] + [
        f'.pin{16+i}(y[{i}])' for i in range(width)]
    tb=['module tb; reg clk=0, reset=1; reg [7:0] x=0;',f'wire [{width-1}:0] y;',
        'top board('+','.join(connections)+');',
        'task edge1; begin #1;clk=1;#1;clk=0;end endtask',
        'initial begin repeat (4) edge1; reset=0; repeat (2) edge1;']
    before=0
    values=[0,*outputs(name)]
    for i,(x,after) in enumerate(zip([*stimulus(),0],values)):
        tb.extend([f'x={x};repeat ({period-1}) edge1;',
                   f'if (y !== {width}\'d{before}) $fatal(1,"early publication row {i}");',
                   f'edge1; if (y !== {width}\'d{after}) $fatal(1,"pad mismatch row {i}");'])
        before=after
    (out/'tb.sv').write_text('\n'.join(tb+['$finish;end endmodule']))
    args=[os.getenv('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'): args+=['-B',os.environ['IVERILOG_BASE']]
    assert run(out,'build',[*args,'-g2012','-s','tb','-o','tb.vvp','tb.sv',
                            deployment/'core.sv',deployment/'ulx3s-85/top.sv'])['status']=='PASS'
    result=run(out,'pads',[os.getenv('VVP','vvp'),'tb.vvp'],180)
    print(name, len(values), period, result)
    return result['status']=='PASS'


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('name',choices=WIDTH)
    p.add_argument('deployment',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    raise SystemExit(0 if check(a.name,a.deployment.resolve(),a.out.resolve()) else 1)
