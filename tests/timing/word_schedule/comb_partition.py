"""Cutpoint comparison of the two emitted combinational netlists for arbitrary old/input words."""
import argparse
import json
from pathlib import Path
import re
import sys
from evaluate import run

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'spec/circuits'))
from partition import checkpoints, expose


def compare(yosys, ordinary, simple, spec, out):
    out.mkdir(parents=True,exist_ok=True)
    raw,wrapper=ordinary.read_text().split('module bio_sampled',1)
    alt,alt_wrapper=simple.read_text().split('module bio_sampled',1)
    assert wrapper==alt_wrapper
    report=json.loads(spec.read_bytes())
    nets=report['functions']['circuits']['nets']
    def ids(rtl):
        return {int(n):int(w) for n,w in re.findall(r'// word-cut (\d+) n(\d+)',rtl)}
    left,right=ids(raw),ids(alt)
    # A cut can be shared only after equality AND the retained bit box are proved.
    certified=[{},{}]
    bounds=[]
    results=[]
    def check(cut=None):
        args=',cuts' if bounds else ''
        iface=f'input [{len(bounds)*32-1}:0] cuts' if bounds else ''
        modules=[]
        for side,(src,ids_) in enumerate([(raw,left),(alt,right)]):
            # expose's seeded masks set zeros. Insert the independently checked
            # fixed-one bits on each shared boundary.
            m=expose(src,certified[side],ids_[cut] if cut is not None else None,iface)
            for lane,(var,ones) in enumerate(bounds):
                if ones:
                    term=f"(cuts[{32*lane}+:32] & 32'h{var:08x})"
                    m=m.replace(term,f"({term} | 32'h{ones:08x})")
            modules.append(m.replace('module bio_cut_step(',f'module side{side}(',1))
        pins='input [639:0] oldpins,'+(iface+',' if iface else '')+'output ok'
        if cut is None:
            goal='l==r';observed=''
        else:
            v=nets[str(cut)]
            goal=f"(p==q && (p & 32'h{(~v['variable_mask']) & 0xffffffff:08x})==32'h{v['fixed_ones']:08x})"
            observed=',p'
        m=f'module m({pins});wire [607:0] l,r; wire [31:0] p,q; side0 a(oldpins,l{args}{observed});side1 b(oldpins,r{args}{observed.replace("p","q")}); assign ok={goal}; endmodule'
        (out/'miter.v').write_text('\n'.join([*modules,m]))
        name='outputs' if cut is None else f'n{cut}'
        stat=run(out,name,[yosys,'-p',f'read_verilog miter.v; prep -top m -flatten; wreduce; opt; techmap; opt -full; check -assert; sat -verify -timeout 20 -prove ok 1 -dump_json {name}-cex.json'],65)
        size=re.findall(r'with (\d+) variables and (\d+) clauses',(out/(name+'.log')).read_text())
        if size:stat.update(variables=int(size[-1][0]),clauses=int(size[-1][1]))
        results.append(dict(obligation=name,**stat))
        return stat['status']=='PASS'
    # Shared arithmetic checkpoints in the decoded cone also cut reconvergent
    # paths through both operands. A checkpoint is a proposal until SAT passes.
    for c,_ in checkpoints(report, 56):
        if c not in left or c not in right:
            continue
        l,r=left[c],right[c]
        if not check(c): break
        info=nets[str(c)]
        for d,key in zip(certified,[l,r]):d[key]=(len(bounds),info['variable_mask'])
        bounds.append((info['variable_mask'],info['fixed_ones']))
    if all(entry['status']=='PASS' for entry in results):
        check()
    ok=results[-1]['obligation']=='outputs' and results[-1]['status']=='PASS'
    (out/'result.json').write_text(json.dumps(dict(status='PASS' if ok else 'UNPROVED',partitions=results),indent=2)+'\n')
    return ok


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('yosys','reference','simplified','spec','out'):p.add_argument(key,type=Path)
    a=p.parse_args()
    sys.exit(not compare(a.yosys.resolve(),a.reference,a.simplified,a.spec,a.out))
