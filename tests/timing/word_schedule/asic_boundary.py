"""Compose the proved portable schedule with the actual TR-1um source wrapper."""
import argparse
import hashlib
import json
from pathlib import Path
import re
from evaluate import run


def check(yosys, deployment, mapped, reference, out):
    out.mkdir(parents=True,exist_ok=True)
    core=(deployment/'core.sv').read_text()
    info=json.loads((deployment/'report.json').read_text())
    schedule=json.loads((deployment/'schedule.json').read_text())
    width=(schedule['project_period']-1).bit_length()
    mapping=json.loads((mapped/'sampled_proof.json').read_text())
    assert mapping['status']=='PASS' and mapping['period_clocks']==schedule['project_period']
    source=(mapped/'sampled_logic/map/source.v').read_text()
    wrapper,async_core=source.split('module bio_sampled(',1)
    assert 'module bio_sampled('+async_core==core.replace('always @(posedge clk)', 'always @(posedge clk or posedge restart)')
    # Check the physical layout of each captured word in the original golden
    # graph. All uses of a masked-away GPIO bit must be removed at the leaf.
    golden=reference.read_text().split('module bio_sampled',1)[0]
    nodes=dict(re.findall(r'wire \[31:0\] (n\d+) = ([^;]+);',golden))
    reads=info['input_mask']
    sources=[k for k,v in nodes.items() if v=='old_and_input[608 +: 32]']
    for name in sources:
        if reads==0xffffffff: continue
        assert not re.search(rf'assign next_state[^;]+ = {name};',golden)
        for expr in nodes.values():
            if re.search(rf'\b{name}\b',expr):
                pins=expr.split(' & ')
                assert len(pins)==2 and name in pins
                mask=nodes[pins[1-pins.index(name)]]
                assert mask.startswith("32'h") and int(mask[4:],16) & ~reads==0
    # Cut only the wrapper instance, after checking the implementation of its core.
    # Observe the exact instance arguments. The two word outputs are arbitrary.
    found=re.findall(r'bio_sampled core\(([^;]+)\);',wrapper)
    assert len(found)==1
    clk,rst,tick,pins,d,oe=found[0].split(',')
    wrapper=wrapper.replace(');',f',input [31:0] cd,ce,output [{width-1}:0] ph,output [31:0] s1,s2,pins,output callclk,callreset,calltick);',1)
    wrapper=wrapper.replace('bio_sampled core('+found[0]+');',f'assign {{{d},{oe}}}={{cd,ce}}; assign ph=phase; assign s1=sync1; assign s2=sync2; assign pins={pins}; assign callclk={clk}; assign callreset={rst}; assign calltick={tick};')
    q=schedule['project_period']
    body=f"""
module m(input clk,reset,input [31:0] gpio,cd,ce,output ok);
wire [31:0] data,oe,s1,s2,pins; wire callclk,callreset,tick; wire [{width-1}:0] ph;
sampled_loop dut(reset,clk,gpio,data,oe,cd,ce,ph,s1,s2,pins,callclk,callreset,tick);
reg [{width-1}:0] refphase;
reg [31:0] first,second;
always @(posedge clk or posedge reset) if(reset) begin refphase<=0;first<=0;second<=0;end
else begin refphase<=refphase=={q-1}?0:refphase+1'b1;first<=gpio & 32'h{reads:08x};second<=first;end
assign ok=(ph==refphase && s1==first && s2==second && pins==second && callclk==clk && callreset==reset &&
tick==(refphase=={q-1}) && data==(cd & 32'h{info['may_drive_mask']:08x}) && oe==(reset?0:ce));
endmodule
"""
    (out/'boundary.v').write_text(wrapper+body)
    script='read_verilog boundary.v; prep -top m -flatten; async2sync; opt; check -assert; sat -seq 2 -set-at 1 reset 1 -prove-skip 1 -prove ok 1 -verify; sat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify'
    result=run(out,'boundary',[yosys,'-p',script],60)
    result.update(source_sha256=hashlib.sha256(source.encode()).hexdigest(),scope='All reference clock edges, two sampled input registers, initialized phase, pad mask and reset gating; separate asynchronous reset rails. External delays and BIO boot excluded.')
    (out/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    if result['status']!='PASS':raise ValueError(result)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('yosys','deployment','mapped','reference','out'):p.add_argument(arg,type=Path)
    a=p.parse_args();check(a.yosys.resolve(),a.deployment,a.mapped,a.reference,a.out)
