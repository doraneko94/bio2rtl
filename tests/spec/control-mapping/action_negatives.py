"""Prove the selected arithmetic model and require SAT witnesses for incorrect priorities."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'circuits'))
from prove import miter
from prove_architecture import verilog


def check(report, solver, out):
    view=json.loads(report.read_text())['architecture']['functional_netlist']
    key,cell=next((k,n) for k,n in view['nodes'].items() if n['kind']=='up_down_counter')
    eq=cell['spec']['equation']
    _,up,(_,down,_,inc),(_,_,dec,_) = eq
    assert (inc,dec)==(['add','q',1],['sub','q',1])
    # Every changed expression reproduces at least one legitimate transition.
    # The priority changes differ only when both independently bound inputs fire.
    cases={'original':eq,'reverse_direction':['select',up,['select',down,'q',dec],['select',down,inc,'q']],
           'up_wins':['select',up,inc,['select',down,dec,'q']],
           'down_wins':['select',down,dec,['select',up,inc,'q']]}
    out.mkdir(parents=True,exist_ok=True)
    for name,new_eq in cases.items():
        altered=deepcopy(view)
        altered['nodes'][key]['spec']['equation']=new_eq
        (out/'design.v').write_text(verilog(altered)[0]+'\n'+miter(report))
        proof='-verify' if name=='original' else f'-falsify -show-inputs -dump_json {name}.json'
        cmd='read_verilog -sv design.v; prep -flatten -top m; techmap; opt -full; sat -timeout 45 -prove ok 1 '+proof
        result=subprocess.run([solver,'-p',cmd],cwd=out,capture_output=True,check=True)
        assert (b'SUCCESS!' if name=='original' else b'model found: FAIL') in result.stdout
        print(name,'PASS' if name=='original' else 'COUNTEREXAMPLE')


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('report','yosys','out'):p.add_argument(k,type=Path)
    a=p.parse_args()
    check(a.report,a.yosys.resolve(),a.out)
