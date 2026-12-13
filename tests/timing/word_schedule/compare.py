"""Drive a periodic sampled interface, change pins during work, and check settled pads."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import shutil
from freeze import CASES, SAMPLES, outputs
from reference import stimulus, outputs as acceptance


def vectors(name):
    if name in CASES:
        return SAMPLES, [x << 16 for x in outputs(name)], 0xffff0000
    if name=='mixer':
        return stimulus(), [x << 16 for x in acceptance(name)], 0xffff0000
    if name!='filter':
        raise ValueError(name)
    q=0
    words=[]
    for x in SAMPLES:
        for i in range(144):
            if (x ^ q) & (1 << (i % 8)):
                q += 1 + 2*((i*19 + i//7) % 63)
            q=(q ^ (q>>1)) & 255
        words.append((q & 1)<<8)
    return SAMPLES, words, 256


def run(name, directory, out):
    x,values,oe=vectors(name)
    spec=json.loads((directory/'schedule.json').read_bytes())
    out.mkdir(parents=True, exist_ok=True)
    # Use the minimum legal interval. The second run cancels work mid-transfer.
    spacing=spec['minimum_strobe_spacing']
    tb="""module tb; reg clk=0,restart=1,enable=0; reg [31:0] x=0; wire [31:0] d,en;
bio_sampled dut(clk,restart,enable,x,d,en);
task edge1; begin #1; clk=1; #1; clk=0; end endtask
task keep; input [31:0] wanted; begin if(d!==wanted || en!==OE) $fatal(1,"d=%h expected=%h oe=%h",d,wanted,en); end endtask
reg [39:0] vectors[0:LAST]; integer i; initial begin $readmemh("vectors.hex",vectors); edge1;keep(0);restart=0;
enable=1;x=255;edge1;enable=0;repeat(7) edge1; restart=1;edge1;keep(0);restart=0;
""".replace('!==OE',f"!==32'h{oe:08x}")
    tb=tb.replace('LAST',str(len(x)))
    (out/'vectors.hex').write_text(''.join(f'{byte:02x}{want:08x}\n' for byte,want in zip(x+[0],[0]+values)))
    tb+=f"""for(i=0;i<={len(x)};i=i+1) begin x={{24'd0,vectors[i][39:32]}};enable=1;edge1;enable=0;keep(vectors[i][31:0]);
repeat({spacing-1}) begin x=~x;edge1;keep(vectors[i][31:0]);end end $finish;end endmodule
"""
    (out/'tb.sv').write_text(tb)
    if sim:=shutil.which(os.getenv('VERILATOR','verilator')):
        subprocess.run([sim,'--binary','--timing','-Wno-fatal','--top-module','tb','tb.sv',directory.resolve()/'core.sv'],cwd=out,check=True,stdout=subprocess.DEVNULL)
        subprocess.run([out.resolve()/'obj_dir/Vtb'],cwd=out,check=True,timeout=180)
    else:
        cc=[os.getenv('IVERILOG','iverilog')]
        if os.getenv('IVERILOG_BASE'):
            cc+=['-B',os.environ['IVERILOG_BASE']]
        subprocess.run([*cc,'-g2012','-s','tb','-o','test.vvp',directory.resolve()/'core.sv','tb.sv'],cwd=out,check=True)
        subprocess.run([os.getenv('VVP','vvp'),'test.vvp'],cwd=out,check=True,timeout=300)
    return dict(status='PASS',independent_vectors=len(x),publication_edges=len(x)+1,checked_hold_edges=(spacing-1)*(len(x)+1),cancelled_transfer=True)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('name');p.add_argument('core',type=Path);p.add_argument('out',type=Path)
    a=p.parse_args()
    result=run(a.name,a.core,a.out)
    (a.out/'result.json').write_text(json.dumps(result,indent=2)+'\n')
