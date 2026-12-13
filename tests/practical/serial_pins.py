"""Compare generated sample RTL and the independently wired DIP models with the sample oracle."""
import argparse, json, os, subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'examples/performance'))
from numbered import instances
from wiring import configuration

def test(report,models,out):
    cfg=configuration(json.loads(report.read_bytes()))
    v=json.loads((ROOT/'examples/serial_pdm_8bit/vectors.json').read_bytes())
    tb="""
module bench;
reg [31:0] drive=0; wire [31:0] sensed, actual, oe;
reg clk=0, restart=1; always #1 clk=!clk;
bio_sampled subject(clk,restart,1'b1,drive,actual,oe);
"""
    body="""
task apply(input [31:0] pins);
begin @(negedge clk); drive=pins; repeat(3) @(posedge clk); @(negedge clk); end
endtask
task check_bit(input expected);
begin if (oe!==65536 || actual[16]!==expected || sensed[16]!==expected)
    $fatal(1,"mismatch pads=%h expected=%b rtl=%b ic=%b oe=%h",drive,expected,actual[16],sensed[16],oe);
end endtask
integer n,i,k,highs;reg [8:0] sum;reg [7:0] residue;reg [31:0] idle;
initial begin
repeat(2) @(negedge clk);restart=0;apply(2048);apply(0);
"""
    prev=0
    for j,(word,expected) in enumerate(zip(v['input'],v['expected_data'])):
        rises=word & ~prev & (4|8|4096)
        if rises:body+=f'apply({word & ~rises});\n'
        body+=f'apply({word}); check_bit({expected>>16});\n'
        prev=word
    body+="""
for(n=0;n<256;n=n+1) begin
    apply(0); check_bit(0);
    for(i=7;i>=0;i=i-1) begin
        idle=2048|(((n>>i)&1)<<1);
        apply(idle); apply(idle|4); apply(idle);
    end
    apply(2056);apply(2048);residue=0;highs=0;
    for(k=0;k<256;k=k+1) begin
        sum={1'b0,residue}+n;residue=sum[7:0];
        apply(6144);check_bit(sum[8]);highs=highs+sensed[16];apply(2048);check_bit(sum[8]);
    end
    if(highs!=n)$fatal(1,"density");
end
$finish;
end endmodule
"""
    iv=[os.getenv('IVERILOG','iverilog')]
    if 'IVERILOG_BASE' in os.environ:iv+=['-B',os.environ['IVERILOG_BASE']]
    def run(fault=None):
        src=out/'fixture.sv'
        src.write_text(tb+instances(cfg,65536,fault)+body)
        subprocess.run(iv+['-g2012','-s','bench','-o',out/'sim',ROOT/'examples/performance/parts.v',models,src],check=True)
        r=subprocess.run([os.getenv('VVP','vvp'),out/'sim'],capture_output=True,text=True,timeout=100)
        if fault is None and r.returncode!=0:raise ValueError(r.stdout)
        if fault is not None and (r.returncode==0 or 'mismatch' not in r.stdout):raise ValueError((fault,r.stdout))
        return r.stdout.splitlines()[0] if fault is not None else 'PASS'
    run();faults={}
    for i,p in enumerate(cfg['assignments']):
        n=p['pins']; changes={}
        if p['device']=='SN74HC595N':changes={'missing latch':{12:n['11']},'wrong bit order':{15:n['7'],7:n['15']}}
        if p['device']=='CD74HC283E' and n['7']!='GND':changes={'broken carry':{7:'GND'}}
        if p['device']=='SN74HC273N':changes={'no feedback clock':{11:'GND'}}
        if p['device']=='SN74HC175N':changes={'unclocked output':{9:'GND'}}
        for name,patch in changes.items():faults[name]=run((i,patch))
    print(json.dumps(dict(status="PASS",settings=256,bits=65536,oracle_samples=len(v['input']),faults=faults),indent=2))
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('report','rtl','out'):p.add_argument(n,type=Path)
    args=p.parse_args();args.out.mkdir(parents=True,exist_ok=True);test(args.report,args.rtl,args.out)
