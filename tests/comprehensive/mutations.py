"""Inject semantic faults into a copy of a frozen program. Compare real generated RTL."""
import argparse
from pathlib import Path
import json
import re
import sys
from assess import HERE, ROOT, oracle, run, sampled

# Each replacement is at a unique site. For an unmasked right shift of an
# unsigned word the mathematical result at distances >=32 is zero.
FAULTS = {
    'unsigned_comparison': ('signed_hysteresis','slti x13,x12,24','sltiu x13,x12,24'),
    'narrow_range': ('programmable_reload_timer','addi x8,x8,1','addi x8,x8,1\n    andi x8,x8,127'),
    'missing_carry_or_borrow': ('wide_signed_accumulator','add x9,x9,x13','addi x9,x9,0'),
    'logical_for_arithmetic': ('variable_shift_engine','sra x8,x8,x13','srl x8,x8,x13'),
    'unmasked_shift': ('variable_shift_engine','logical:\n    srl','logical:\n    sltiu x12,x13,32\n    beqz x12,clear\n    srl'),
    'crc_polynomial': ('serial_crc16','li x11,4129','li x11,4128'),
    'omit_current_input': ('majority_history_5','mv x13,x8','andi x13,x8,30'),
    'shared_lanes': ('dual_lane_nonlinear_filter','clipped_1:\n','clipped_1:\n    mv x9,x8\n'),
    'old_crc_capture': ('serial_crc16','mv x5,x21','mv x14,x8\n    mv x5,x21'),
    'missing_commit': ('serial_limit_alarm','beqz x12,receive','beq x0,x0,receive'),
    'active_high_bus': ('open_drain_handshake','mv x21,x12','ori x12,x12,16\n    mv x21,x12'),
}

def check(label,mutation,cli,sim,out,model=oracle,sources=HERE/"sources"):
    name,old,new = mutation
    work=out/label
    work.mkdir(parents=True)
    source=(sources/f'{name}.S').read_text()
    assert source.count(old)==1
    source=source.replace(old,new)
    if label=='old_crc_capture':
        source=source.replace('mv x9,x8','mv x9,x14')
    path=work/'changed.S'
    path.write_text(source)
    subprocess_result=run(work,'link',[sys.executable,ROOT/'examples/assemble_bio.py',path,sim,work/'machine'],90)
    if subprocess_result['status']!='PASS':
        return subprocess_result
    rec=run(work,'extract',[cli,'spec',work/'machine/program.dis','--emit-models','-o',work/'model'],90)
    if rec['status']!='PASS':
        return rec
    rows=list(model.evaluate(name,model.samples(name)))
    result=sampled(work,work/'model/sampled-circuits.sv',rows)
    match=re.search(r'row\s+(\d+) data ([a-f\d]+) oe ([a-f\d]+) expected ([a-f\d]+)',(work/'rtl-compare.log').read_text())
    if result['status']=='FAIL' and match:
        i=int(match[1])
        return dict(status='DETECTED',program=name,row=i,pins=rows[i][0],actual_DATA=int(match[2],16),
                    actual_OE=int(match[3],16),expected_DATA=rows[i][1],expected_OE=rows[i][2],
                    prehistory='Replay frozen default stimuli through this row, including reset.')
    return dict(status='UNDETECTED' if result['status']=='PASS' else 'ERROR',detail=result)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('cli','sim','out'):
        p.add_argument(arg,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    records={}
    for label,mutation in FAULTS.items():
        records[label]=check(label,mutation,a.cli,a.sim,a.out)
        print(label,records[label]['status'],flush=True)
        (a.out/'results.json').write_text(json.dumps(records,indent=2)+'\n')
    raise SystemExit(any(r['status']!='DETECTED' for r in records.values()))
