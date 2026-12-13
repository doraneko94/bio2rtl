"""Break the arithmetic, storage, schedule, or publication of an actual generated core."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
import shutil
from prove import check


def run(yosys, reference, deployed, out):
    source=(deployed/'core.sv').read_text()
    plan=json.loads((deployed/'schedule.json').read_text())
    count=plan['operator_clocks']
    ops=[s['op'] for s in plan['stages']]
    start,period=next((i,k) for i in range(count) for k in range(3, min(32,(count-i)//3)+1)
                      if len(set(ops[i:i+k]))>1 and ops[i:i+k]*3==ops[i:i+3*k])
    advance="end else if (active) phase<=phase+1'b1;"

    # Select an actual immediate consumed by the generated round operator.
    immediate = re.search(r": (xor_in[01] = 32'h([0-9a-f]{8});)", source)
    if not immediate:
        raise ValueError("no scheduled XOR round constant")
    changed = immediate[1].replace(immediate[2], f"{int(immediate[2],16)^1:08x}")
    changes={
        'skip_round':(advance,f"end else if (active) phase<=phase=={start} ? phase+{period+1} : phase+1'b1;"),
        'repeat_round':(advance,f"end else if (active) phase<=phase=={start+period} ? {start+1} : phase+1'b1;"),
        'shift_signedness':('shr_in0 >> shr_in1[4:0]','$signed(shr_in0) >>> shr_in1[4:0]'),
        'missing_final_stage':(f'active && phase=={count}',f'active && phase=={count-1}'),
        'extra_stage':(f'active && phase=={count}',f'active && phase=={count+1}'),
        'round_constant':(immediate[1], changed),
        'overwrite_temporary':('tmp0 <= write0','tmp0 <= ~write0'),
        'read_live_pins':(' = snapshot;', ' = sampled_gpio;'),
        'arithmetic_width':('add_in0 + add_in1','(add_in0 + add_in1) & 16\'hffff'),
        'early_data':('end else if (active) phase<=phase+1\'b1;', 'end else if (active) begin phase<=phase+1\'b1; pad_data<=tmp0; end'),
        'early_oe':('end else if (active) phase<=phase+1\'b1;', 'end else if (active) begin phase<=phase+1\'b1; pad_oe<=0; end'),
        'destroy_reset':('pad_data <= 32\'h00000000;','pad_data <= 32\'h00000001;'),
    }
    # Exchange two different phase controls, reproducing the wrong order while
    # retaining the operator set, all constants and the total number of clocks.
    schedule=re.search(r'(reg \[31:0\] write0; always @\* begin case \(phase\)\n)(.*?)(default:)',source,re.S)
    rows=schedule[2].splitlines()
    first,second=(row.split(':',1) for row in rows[:2])
    a,rest_a=first[0].split(',')[0],first[0].split(',')[1:]
    b,rest_b=second[0].split(',')[0],second[0].split(',')[1:]
    changes['operation_order']=(schedule[2], '\n'.join([','.join([b]+rest_a)+':'+first[1],','.join([a]+rest_b)+':'+second[1],*rows[2:]])+'\n')
    def one(item):
        name,(before,after)=item
        if before not in source:
            raise ValueError((name,before))
        dest=out/name
        dest.mkdir(parents=True,exist_ok=True)
        (dest/'core.sv').write_text(source.replace(before,after,1))
        shutil.copyfile(deployed/'schedule.json',dest/'schedule.json')
        if check(yosys,reference,dest,dest/'check'):
            raise ValueError('mutant passed: '+name)
        report=json.loads((dest/'check/result.json').read_text())
        failed=[k for k,v in report['partitions'].items() if v['status']=='COUNTEREXAMPLE']
        assert failed and all((dest/'check'/(k+'-cex.json')).exists() for k in failed),name
        return name,failed
    with ThreadPoolExecutor(3) as pool:
        result=dict(pool.map(one,changes.items()))
    (out/'result.json').write_text(json.dumps(result,indent=2)+'\n')


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('yosys','reference','deployed','out'):
        p.add_argument(arg,type=Path)
    a=p.parse_args()
    run(a.yosys.resolve(),a.reference,a.deployed,a.out)
