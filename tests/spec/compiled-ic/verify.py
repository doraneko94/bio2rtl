"""Check a sampled core and an independently rewired physical package simulation."""
import json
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


def write_reference(case, work):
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


def formal(case, cli, listing, work, tools):
    write_reference(case, work)
    subprocess.run([cli,'deploy',listing,'-o',work/'candidate'],check=True,timeout=120)
    prove_cores(work,*tools)


def sweep(case):
    (data, shift, store, run, tick), inputs, outputs = case.pins()
    if case.serial:
        set_operand = (f"for (b={case.width-1}; b>=0; b=b-1) begin "
                       f"drive[{data}]=(word_value >> b) & 1; pulse({shift}); end pulse({store});")
    else:
        set_operand = ' '.join(f'drive[{p}]=word_value[{i}];' for i, p in enumerate(inputs))
    replacements = dict(SET_OPERAND=set_operand, RUN=run, TICK=tick, MASK=case.mask,
                        MAILBOX=int(case.family=='mailbox'), WIDTH=case.width, CLAMP=int(case.clamp),
                        SENSED='{'+','.join(f'sensed[{p}]' for p in reversed(outputs))+'}')
    bench=(HERE/'exhaustive.sv').read_text()
    for key, value in replacements.items():
        bench=bench.replace('@'+key+'@', str(value))
    return bench


def package_trace(case, design, out, inputs, expected, oe, trained, mutation=None):
    catalog = json.loads((ROOT/'technology/deployment/devices.json').read_bytes())
    package_table(design, {p['part']:p for p in catalog})   # power, unused pins and drivers
    (out/'trace.hex').write_text(''.join(f'{pins:08x}{value:08x}\n' for pins,value in zip(inputs,expected)))
    bench = f'''module fixture;
reg [31:0] drive;
wire [31:0] sensed;
{instances(design, oe, mutation)}
reg [63:0] words[0:{len(inputs)-1}];
integer i;
{sweep(case)}
initial begin
    $readmemh("trace.hex", words);
    for(i=0;i<{len(inputs)};i=i+1) begin
        drive=words[i][63:32]; #5;
        if (i>={trained} && (sensed & 32'h{oe:x}) !== words[i][31:0])
            $fatal(1,"sample %d got %h expected %h",i,sensed & 32'h{oe:x},words[i][31:0]);
    end
    sweep;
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
    result = subprocess.run([os.environ.get('VVP','vvp'),'fixture.vvp'],cwd=out,
                            capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise ValueError(result.stdout + result.stderr)
