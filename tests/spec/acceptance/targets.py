"""Compare generated sampled RTL at its registered publication boundary and exercise both targets."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

from reference import WIDTH, stimulus, outputs


def run(folder, key, argv, limit=120):
    log = folder / (key + '.log')
    stats = folder / (key + '.time')
    with log.open('w') as out:
        try:
            p = subprocess.run(['/usr/bin/time','-f','%e %M','-o',stats,
                                'timeout','-k','5',str(limit),*argv],cwd=folder,
                               stderr=subprocess.STDOUT,stdout=out)
        except OSError as e:
            return dict(status='ERROR',reason=str(e))
    line=stats.read_text().splitlines()[-1].split()
    result=dict(status={0:'PASS',124:'TIMEOUT'}.get(p.returncode,'FAIL'),
                seconds=float(line[0]), peak_kib=int(line[1]))
    if p.returncode:
        result['reason']=log.read_text(errors='replace').strip().splitlines()[-3:]
    return result


def compare(folder,name,rtl):
    return compare_samples(folder, rtl, WIDTH[name], stimulus(), list(outputs(name)))


def compare_samples(folder, rtl, width, samples, values):
    mask=((1<<width)-1)<<16
    lines=['module tb; reg clk=0, restart=1; reg [31:0] x=0; wire [31:0] d,oe;',
           "bio_sampled uut(clk,restart,1'b1,x,d,oe);",
           'task step; begin #2;clk=1;#2;clk=0;end endtask',
           'initial begin step;restart=0;']
    for i,x in enumerate(samples+[0]):
        expect=(values[i-1]<<16) if i else 0
        lines.append(f"x={x};step;if ((d & 32'h{mask:x}) !== 32'h{expect:x} || oe !== 32'h{mask:x}) $fatal(1,\"row {i}\");")
    (folder/'tb.sv').write_text('\n'.join(lines+['$finish;end endmodule']))
    args=[os.getenv('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'):
        args+=['-B',os.environ['IVERILOG_BASE']]
    build=run(folder,'compile',[*args,'-g2012','-s','tb','-o','test.vvp','tb.sv',rtl])
    return build if build['status']!='PASS' else run(folder,'compare',[os.getenv('VVP','vvp'),'test.vvp'])


def board(folder,width,rtl):
    # ULX3S v3.0.8/3.1.8, CABGA381. First eight outputs on LEDs, remainder on J1.
    # Same pin assignments as the official 318.lpf. No logic from the reference in the wrapper.
    sites='B11 C11 A10 A11 A9 B10 B9 C10'.split()
    outputs='B2 C2 C1 D2 D1 E2 E1 H3 A7 A8 C8 B8 C6 C7 A6 B6'.split()
    pins=[('clk','G2')]+[(f'x[{i}]',s) for i,s in enumerate(sites)]+[
        (f'y[{i}]',s) for i,s in enumerate(outputs[:width])]
    (folder/'pins.lpf').write_text(''.join(f'LOCATE COMP "{port}" SITE "{site}";\nIOBUF PORT "{port}" IO_TYPE=LVCMOS33;\n' for port,site in pins))
    (folder/'board.sv').write_text(f"""module top(input clk,input [7:0] x,output [{width-1}:0] y);
reg [7:0] s1=0,s2=0; reg restart=1; reg [13:0] phase=0;
always @(posedge clk) begin restart<=0;s1<=x;s2<=s1;phase<=phase+1'b1;end
wire [31:0] d,e;
bio_sampled core(clk,restart,&phase,{{24'b0,s2}},d,e);
genvar i;generate for(i=0;i<{width};i=i+1) assign y[i]=e[16+i]?d[16+i]:1'bz;endgenerate
endmodule
""")
    reports={}
    stages=[('synth',[os.getenv('YOSYS','yosys'),'-p',f'read_verilog -sv {rtl} board.sv; synth_ecp5 -top top -json synth.json']),
            ('route',[os.getenv('NEXTPNR_ECP5','nextpnr-ecp5'),'--85k','--package','CABGA381','--speed','6','--seed','1','--freq','25','--json','synth.json','--lpf','pins.lpf','--textcfg','top.config','--report','route.json']),
            ('pack',[os.getenv('ECPPACK','ecppack'),'--compress','top.config','top.bit'])]
    for stage,cmd in stages:
        reports[stage]=run(folder,stage,cmd)
        if reports[stage]['status']!='PASS':
            break
    if (folder/'route.json').exists():
        r=json.loads((folder/'route.json').read_text())
        reports['resources']={k:v['used'] for k,v in r['utilization'].items() if v['used']}
        reports['fmax']=r['fmax']
    if reports.get('pack',{}).get('status')=='PASS':
        reports['sha256']=sha256((folder/'top.bit').read_bytes()).hexdigest()
    return reports


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('binary','images','cores','out'):
        p.add_argument(key,type=Path)
    p.add_argument('--reserve',action='store_true')
    p.add_argument('--target',choices=['logic','fpga'],required=True)
    a=p.parse_args()
    for name,width in WIDTH.items():
        if name.endswith('_reserve') != a.reserve:
            continue
        folder=(a.out/name).resolve()
        folder.mkdir(parents=True,exist_ok=True)
        rtl=(a.cores/name/'sampled-circuits.sv').resolve()
        dis=(a.images/name/'program.dis').resolve()
        if a.target=='logic':
            # Sample timing and pad contract supplied by the test fixture.
            ios=',\n'.join(f'{{name="PAD{i}",gpio={i}}}' for i in [*range(8),*range(16,16+width)])
            (folder/'project.toml').write_text(f'schema="bio2rtl-project-v1.1"\nname="{name}"\nprogram="program.dis"\nio=[{ios}]\n[clock]\nmode="timing-equivalent"\nsource="time_ref"\n[timing]\nquantum_sampled=true\nbio_clock_hz=25000000\ngpio_sync_bypass_mask=0\nquantum_divider_raw=1073741824\ntolerance_ps=0\n')
            (folder/'program.dis').write_bytes(dis.read_bytes())
            result={'sample_rtl':compare(folder,name,rtl) if rtl.exists() else {'status':'UNSUPPORTED'},
                    'tr1um':run(folder,'tr1um',[a.binary.resolve(),'build',folder/'program.dis','-c','project.toml','--build-dir','tr1um'],60)}
            result['deploy'] = run(folder, 'deploy', [
                a.binary.resolve(), 'deploy', folder/'program.dis', '-c', 'project.toml', '-o', 'portable',
            ], 90)
        else:
            result=board(folder,width,rtl) if rtl.exists() else {'status':'UNSUPPORTED'}
        (folder/(a.target+'.json')).write_text(json.dumps(result,indent=2)+'\n')
        print(name, a.target, {k:v.get('status') for k,v in result.items() if isinstance(v,dict) and 'status' in v},flush=True)
