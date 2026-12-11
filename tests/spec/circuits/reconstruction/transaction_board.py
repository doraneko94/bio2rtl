"""Connect the independent numbered board to the existing resolved-pad I²C bench."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'production'))
from packages import miter

def run(folder, compiler, runtime, library, half_ns, rated_only=False):
    if half_ns <= 0:
        raise ValueError("Sample clock half-period must be positive")
    r=json.loads((folder/'report.json').read_bytes())
    board,=[c for c in r['allocation']['configurations'] if c.get('event_bank')]
    rtl=miter(board['assignments'],False,0,physical_ports=True)
    rtl+="""
module top(input clk,reset,pin16,inout pin17,pin18,pin19);
wire [31:0] x={12'b0,pin19,pin18,pin17,pin16,16'b0};
wire [31:0] data,oe;
pin_board board(clk,reset,x,data,oe);
assign pin17 = oe[17] ? data[17] : 1'bz;
assign pin18 = oe[18] ? data[18] : 1'bz;
assign pin19 = oe[19] ? data[19] : 1'bz;
endmodule
"""
    path=folder/'bus-board.v'
    path.write_text(rtl)
    tb=Path(__file__).resolve().parents[3]/'deploy/i2c_tb.sv'
    suffix = '-rated' if rated_only else ''
    code=folder/f'bus-bench-{half_ns}ns{suffix}'
    subprocess.run([compiler,*(['-B',library] if library else []),f'-DBOARD_CLOCK_HALF_NS={half_ns}',*(['-DRATED_BUS_ONLY'] if rated_only else []),'-g2012','-s','testbench','-o',code,path,tb],check=True)
    p=subprocess.run([runtime,code],stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    (folder/(code.name+'.log')).write_bytes(p.stdout)
    print(p.stdout.decode(),end='')
    return p.returncode

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('folder',type=Path)
    p.add_argument('--iverilog',default='iverilog')
    p.add_argument('--vvp',default='vvp')
    p.add_argument('--ivl-library',type=Path)
    p.add_argument('--sample-half-period-ns',type=int,default=20,help='Ideal digital sample clock; independent of the installed oscillator')
    p.add_argument('--rated-only',action='store_true',help='Start with a clocked reset and only exercise the 100/400 kHz profiles')
    a=p.parse_args()
    sys.exit(run(a.folder,a.iverilog,a.vvp,a.ivl_library,a.sample_half_period_ns,a.rated_only))
