"""Second-seed sample comparison and a finite post-synthesis ECP5 pin replay."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
from assess import HERE, oracle, holdout, sampled, run, official

def gate_test(folder, board, rows, model, name, q):
    result=run(folder,'lower',[os.environ.get('YOSYS','yosys'),'-Q','-p',
        f'read_json {board/"synth.json"}; write_verilog -noattr -noexpr -selected gate.v'],45)
    if result['status']!='PASS':
        return result
    # Only top is implemented; vendor simulation cells supply the primitive behavior.
    # Avoid emitting duplicate stub definitions from the synthesis JSON.
    top=(folder/'gate.v').read_text()
    start=top.index('module top(')
    (folder/'gate.v').write_text(top[start:top.index('endmodule',start)+9])
    src=(board/'top.sv').read_text().splitlines()[0]
    import re
    pins=re.findall(r'(input|output|inout) wire pin(\d+)',src)
    connections=['.clk(clk)','.reset(reset)']
    decl=['reg [31:0] x=0; wire [31:0] y;']
    for direction,number in pins:
        n=int(number)
        value=f'x[{n}]' if direction=='input' else f'y[{n}]'
        if direction=='inout':
            decl.append(f"pullup(y[{n}]); assign y[{n}]=x[{n}]?1'bz:1'b0;")
        connections.append(f'.pin{n}({value})')
    _,first,width=model.PINS[name]
    checkmask=((1<<width)-1)<<first
    pattern = rows[:192]
    words=''.join(f'{x:08x}{d:08x}{oe:08x}\n' for x,d,oe in pattern)
    (folder/'gate.hex').write_text(words)
    bidirectional=[int(n) for direction,n in pins if direction=='inout']
    # Probe in a clock-free interval. With the peer released, a released bus
    # must pull high. With the peer low, active-high drive would resolve to X.
    probes='\n'.join(f"""
      x[{n}]=1; #1;
      if(y[{n}] !== (v[i-1][{n}] ? v[i-1][{32+n}] : 1'b1))
        $fatal(1,"released-peer mismatch on pad {n}, row %d",i-1);
      x[{n}]=0; #1;
      if(y[{n}] !== 1'b0) $fatal(1,"low-peer contention on pad {n}, row %d",i-1);"""
                     for n in bidirectional)
    tb='\n'.join(decl)+f"""
reg clk=0,reset=1; top dut({','.join(connections)});
task step;begin #2;clk=1;#2;clk=0;end endtask
reg [95:0] v[0:{len(pattern)-1}];
reg [31:0] expected; integer i;
initial begin
  $readmemh("gate.hex",v);
  repeat(4) step;reset=0;repeat(2) step;
  for(i=0;i<={len(pattern)};i=i+1) begin
    x=(i<{len(pattern)})?v[i][95:64]:0; repeat({q}) step;
    if(i>0) begin
      expected=v[i-1][63:32];
      if((y & 32'h{checkmask:08x})!==expected)
        $fatal(1,"mapped pad row %d got %h expected %h",i-1,y,expected);
      {probes}
    end
  end
  $finish;
end
endmodule
"""
    (folder/'board-tb.sv').write_text('module tb;\n'+tb)
    lib=Path(os.environ['BIO2RTL_PROOF_YOSYS']).parents[1]/'share/yosys/ecp5'
    iv=[os.environ.get('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'): iv+=['-B',os.environ['IVERILOG_BASE']]
    compile_result=run(folder,'gate-compile',[*iv,'-g2012','-s','tb','-I',lib,'-o','gate.vvp','board-tb.sv','gate.v',lib/'cells_sim.v',lib.parent/'simcells.v'],60)
    if compile_result['status']!='PASS':return compile_result
    result=run(folder,'gate-sim',[os.getenv('VVP','vvp'),'gate.vvp'],150)
    return dict(result,samples=len(pattern),observed_output_mask=checkmask, resolved_bidirectional=bidirectional)

def check(name,args):
    model=oracle if name in oracle.PINS else holdout
    source=args.work/('final' if model is oracle else 'holdout')/name
    if args.final_build:
        source=args.work/'ship'/name
    dest=args.out/name
    dest.mkdir(parents=True)
    rows=list(model.evaluate(name,model.samples(name,args.seed)))
    image=HERE/'listings'/f'{name}.bin'
    q=16384 if image.stat().st_size>2048 else 512
    result={'seed':args.seed,'digest':model.digest(rows),'samples':len(rows)}
    rtl=source/'portable/core.sv'
    if not rtl.exists():rtl=source/'spec/sampled-circuits.sv'
    if args.shared_board:
        board=args.work/'shared'/name/'deployment/ulx3s-85'
        if not (board/'top.bit').is_file():raise ValueError(f'no packed shared design for {name}')
        result['mapped_pins']=gate_test(dest,board,rows[:16],model,name,q)
        (dest/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        return
    if not args.mapped_only:
        result['rtl']=sampled(dest,rtl,rows)
    board=source/'portable/ulx3s-85'
    if args.final_build and (source/'led-board/ulx3s-85/synth.json').exists():
        board=source/'led-board/ulx3s-85'
    if (board/'synth.json').exists():
        result['mapped_pins']=gate_test(dest,board,rows,model,name,q)
    (dest/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    if not args.mapped_only:
        result['apb']=official(dest,image,rows,q,args.sim,q//3)
    (dest/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    print(name,{k:v.get('status') for k,v in result.items() if isinstance(v,dict)},flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('work','out','sim'):
        p.add_argument(arg,type=lambda s:Path(s).resolve())
    p.add_argument('names',nargs='*')
    p.add_argument('--seed',type=int,default=20261214)
    p.add_argument('--final-build',action='store_true')
    p.add_argument('--shared-board',action='store_true',help='Replay 16 settled observations on an already packed shared design')
    p.add_argument('--mapped-only',action='store_true')
    p.add_argument('--jobs',type=int,default=2)
    a=p.parse_args()
    with ThreadPoolExecutor(a.jobs) as pool:
        list(pool.map(lambda n:check(n,a),a.names or [*oracle.PINS,*holdout.PINS]))
