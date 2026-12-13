"""Place the strict snapped core behind the existing ULX3S sample project's pins.

R is the last effective edge of reset_pipe[1]. Acquisition and the divider
already reside in sampled_loop. No additional input pipeline or strobe is used.
"""
import json
import os
from pathlib import Path
import shutil
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'word_schedule'))
from evaluate import run


def build(source, board, out):
    out.mkdir(parents=True, exist_ok=True)
    portmap, marker, _ = (board/'top.sv').read_text().partition('(* ASYNC_REG="TRUE" *) reg [31:0] meta, samples;')
    if not marker or 'wire [31:0] raw =' not in portmap:
        raise ValueError('unsupported sample board interface')
    shutil.copyfile(source, out/'core.sv')
    shutil.copyfile(board/'pins.lpf', out/'pins.lpf')
    (out/'top.sv').write_text(portmap + '''(* ASYNC_REG="TRUE" *) reg [1:0] reset_pipe;
always @(posedge clk or posedge reset) if(reset) reset_pipe<=3; else reset_pipe<={reset_pipe[0],1'b0};
sampled_loop core(.reset(reset_pipe[1]),.time_ref(clk),.gpio_sample(raw),.data(d),.oe(oe));
endmodule
''')
    tasks = [('synth',[os.environ.get('YOSYS','yosys'),'-p','read_verilog -sv core.sv top.sv; synth_ecp5 -top top -json synth.json'],180),
             ('route',[os.environ.get('NEXTPNR_ECP5','nextpnr-ecp5'),'--85k','--package','CABGA381','--speed','6','--seed','1','--freq','25','--json','synth.json','--lpf','pins.lpf','--textcfg','top.config','--report','route.json'],240),
             ('pack',[os.environ.get('ECPPACK','ecppack'),'top.config','top.bit'],60)]
    measurements={}
    for name, cmd, limit in tasks:
        measurements[name]=run(out,name,cmd,limit)
        (out/'measurements.json').write_text(json.dumps(measurements,indent=2)+'\n')
        if measurements[name]['status']!='PASS':
            return False
    return True

if __name__=='__main__':
    sys.exit(not build(*(Path(p).resolve() for p in sys.argv[1:])))
