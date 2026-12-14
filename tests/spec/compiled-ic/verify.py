"""Check a sampled core and an independently rewired physical package simulation."""
import os
import subprocess
import sys
from cohort import HERE, scatter

ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT/'tests/practical'))
sys.path.insert(0, str(ROOT/'examples/performance'))
from check_bio_c_sources import prove_cores
from numbered import instances
from wiring import package_table
import json


def formal(case, cli, listing, work, tools):
    controls, inputs, outputs = case.pins()
    data, shift, store, run, tick = controls
    pack = [f'published[{outputs.index(p)}]' if p in outputs else "1'b0" for p in reversed(range(32))]
    constants = dict(WIDTH=case.width, OPERAND='setting' if case.serial else
                     '{'+','.join(f'sampled_gpio[{p}]' for p in reversed(inputs))+'}',
                     PUBLISHED=('value[W-1]' if case.family == 'mailbox' else 'value' if case.clamp else 'carry'),
                     OE=f"32'h{scatter(case.mask, outputs):08x}",
                     PREVIOUS=(1 << run if case.family == 'mailbox' else 0),
                     PACK='{'+','.join(pack)+'}', SHIFT=shift or 0, STORE=store or 0,
                     DATA=data or 0, RUN=run, TICK=tick, MAILBOX=int(case.family == 'mailbox'),
                     CLAMP=int(case.clamp))
    verilog = (HERE/'reference.sv').read_text()
    for key, value in constants.items():
        verilog = verilog.replace('@'+key+'@', str(value))
    (work/'reference').mkdir()
    (work/'reference/core.sv').write_text(verilog)
    subprocess.run([cli,'deploy',listing,'-o',work/'candidate'],check=True,timeout=120)
    prove_cores(work,*tools)


def package_trace(case, design, out, inputs, expected, oe, trained):
    catalog = json.loads((ROOT/'technology/deployment/devices.json').read_bytes())
    package_table(design, {p['part']:p for p in catalog})   # power, unused pins and drivers
    (out/'trace.hex').write_text(''.join(f'{pins:08x}{value:08x}\n' for pins,value in zip(inputs,expected)))
    bench = f'''module fixture;
reg [31:0] drive;
wire [31:0] sensed;
{instances(design, oe)}
reg [63:0] words[0:{len(inputs)-1}];
integer i;
initial begin
    $readmemh("trace.hex", words);
    for(i=0;i<{len(inputs)};i=i+1) begin
        drive=words[i][63:32]; #5;
        if (i>={trained} && (sensed & 32'h{oe:x}) !== words[i][31:0])
            $fatal(1,"sample %d got %h expected %h",i,sensed,words[i][31:0]);
    end
    $finish;
end
endmodule
'''
    (out/'fixture.sv').write_text(bench)
    iv=[os.environ.get('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'):
        iv.extend(['-B',os.environ['IVERILOG_BASE']])
    subprocess.run([*iv,'-g2012','-s','fixture','-o','fixture.vvp',ROOT/'examples/performance/parts.v',
                    'fixture.sv'],cwd=out,check=True,timeout=60)
    subprocess.run([os.environ.get('VVP','vvp'),'fixture.vvp'],cwd=out,check=True,timeout=60)
