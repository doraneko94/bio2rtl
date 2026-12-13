"""Qualify wide GPIO on the ULX3S using onboard LED outputs and unshared header inputs."""
import json
from pathlib import Path
import shutil
import sys
from assess import run

def build(portable, template, report, dest):
    r=json.loads(report.read_text())['semiconductor_selection']['requirements']
    inputs,outputs=r['input_pins'],r['output_pins']
    # Same 3.1.8 sites as src/deploy/board.rs and tests/spec/acceptance/targets.py.
    header='B11 C11 A10 A9 B10 B9 C10 A7 A8 C8 B8 C6 C7 A6 B6 A4 A5 A2 B1 C4 B4 H18 H17 F17 G18 C18 D17'.split()
    leds='B2 C2 C1 D2 D1 E2 E1 H3'.split()
    assert not set(inputs)&set(outputs) and len(inputs)<=len(header) and len(outputs)<=len(leds)+len(header)-len(inputs)
    dest.mkdir(parents=True)
    shutil.copy2(portable/'core.sv',dest.parent/'core.sv')
    shutil.copy2(template/'build.sh',dest)
    pins={'clk':'G2','reset':'A11',**{f'pin{n}':p for n,p in zip(inputs,header)},**{f'pin{n}':p for n,p in zip(outputs,leds+header[len(inputs):])}}
    (dest/'pins.lpf').write_text(''.join(f'LOCATE COMP "{key}" SITE "{site}";\nIOBUF PORT "{key}" IO_TYPE=LVCMOS33;\n' for key,site in pins.items())+'FREQUENCY PORT "clk" 25 MHz;\n')
    ports=['input wire reset','input wire clk',*[f'input wire pin{i}' for i in inputs],*[f'output wire pin{i}' for i in outputs]]
    # Reuse the generated synchronization/reset/phase logic; both projects use
    # the same configured Quantum. The functional core is emitted by deploy.
    top=(template/'top.sv').read_text()
    pos=top.index('(* ASYNC_REG=')
    phase_line=next(line for line in top.splitlines() if 'wire tick =' in line)
    if "9'd511" not in phase_line:raise ValueError('expected the configured period of 512')
    (dest/'top.sv').write_text('module top('+', '.join(ports)+');\nwire [31:0] d,oe;\n'+
        ''.join(f"assign pin{i} = oe[{i}] ? d[{i}] : 1'bz;\n" for i in outputs)+
        'wire [31:0] raw={'+','.join(f'pin{i}' if i in inputs else "1'b0" for i in reversed(range(32)))+'};\n'+top[pos:])
    result=run(dest,'fpga',['bash','build.sh'],200)
    (dest/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    return result
if __name__=='__main__':
    print(build(*(Path(x).resolve() for x in sys.argv[1:])))
