"""Compare the optimized combinational root vector and check admission boundaries."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from evaluate import project, run


def check(cli,root,name,yosys):
    out=root/name/'mode-check'
    out.mkdir(parents=True,exist_ok=True)
    sampled=root/name/'shared'
    plan=json.loads((sampled/'deployment/schedule.json').read_text())
    required=plan['minimum_strobe_spacing']
    results={}
    for kind,mode,q,allowed in [('shared','sample-equivalent',required-1,False),('shared','sample-equivalent',required,True),('shared','timing-equivalent',16384,False)]:
        project(out,name,kind,q)
        cfg=out/'project.toml'
        cfg.write_text(cfg.read_text().replace('sample-equivalent',mode))
        p=subprocess.run([cli,'deploy',out/'program.dis','-c',cfg,'-o',out/f'check-{mode}-{q}'],capture_output=True,text=True)
        assert (p.returncode==0)==allowed, (p.returncode,p.stderr)
        if not allowed:
            assert 'UNSUPPORTED:' in p.stderr,p.stderr
        results[f'{mode}-{q}']=dict(admitted=allowed,diagnostic=p.stderr.strip() if not allowed else None)
    (out/'admission.json').write_text(json.dumps(results,indent=2)+'\n')
    if not (root/name/'simplified/deployment/core.sv').is_file():return
    def combinational(kind):
        return (root/name/kind/'deployment/core.sv').read_text().split('module bio_sampled',1)[0]
    (out/'words.v').write_text(combinational('combinational')+combinational('simplified').replace('bio_cut_step','simple_step')+"""
module m(input [639:0] words,output ok); wire [607:0] a,b;
bio_cut_step g(words,a); simple_step d(words,b); assign ok=a==b; endmodule
""")
    report=run(out,'combinational-proof',[yosys,'-p','read_verilog words.v; prep -top m -flatten; techmap; opt -full; check -assert; sat -verify -prove ok 1'],120)
    (out/'combinational-proof.json').write_text(json.dumps(report,indent=2)+'\n')
    if report['status']!='PASS':
        raise RuntimeError(report)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('cli',type=Path);p.add_argument('out',type=Path);p.add_argument('name')
    a=p.parse_args();check(a.cli.resolve(),a.out.resolve(),a.name,os.environ['BIO2RTL_PROOF_YOSYS'])
