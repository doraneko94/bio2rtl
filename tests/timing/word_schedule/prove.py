"""Check binding and one-edge refinement against the original combinational cut RTL.

Only node and destination suggestions come from the schedule. Recover all operand
identities, final roots, reset values and old-bank publication from the golden RTL.
Prove the operator/operand relation before abstracting its result in the controller.
"""
import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re
import sys
import os
import time
import subprocess


def check(yosys, reference, deployed, folder):
    folder.mkdir(parents=True, exist_ok=True)
    golden = reference.read_text()
    rtl = (deployed/'core.sv').read_text()
    record = json.loads((deployed/'schedule.json').read_text())
    stages = record['stages']
    count = len(stages)
    period = record['project_period']
    if period < count + 2 or record['minimum_strobe_spacing'] != count+2:
        raise ValueError('sample deadline')
    eqs = {int(n): rhs for n,rhs in re.findall(r'wire \[31:0\] n(\d+) = ([^;]+);', golden)}
    seed = {int(k)//32:v for k,v in re.findall(r"state\[(\d+) \+: 32\] <= (32'h[0-9a-f]+);",golden)}
    root = {int(k)//32:int(v) for k,v in re.findall(r'assign next_state\[(\d+) \+: 32\] = n(\d+);',golden)}
    full_seed = re.search(r"state <= 608'h([a-f0-9]{152});", golden)
    if full_seed and not seed:
        bits = int(full_seed[1], 16)
        seed = {word: f"32'h{(bits >> (32 * word)) & 0xffffffff:08x}" for word in root}
    assert seed and set(root)==set(seed)
    leaves = {}
    for n,rhs in eqs.items():
        if rhs.startswith("32'h"):
            leaves[n] = rhs
        elif m := re.fullmatch(r'old_and_input\[(\d+) \+: 32\]',rhs):
            reg = int(m[1])//32
            leaves[n] = 'snapshot' if reg==19 else f'state{reg}'
    allocated = {}
    holder = {}
    alias = {}
    for n,rhs in eqs.items():
        m = re.fullmatch(r'n(\d+) & n(\d+)',rhs)
        if m:
            a,b = map(int,m.groups())
            if leaves.get(b)=="32'hffffffff": alias[n]=alias.get(a,a)
            elif leaves.get(a)=="32'hffffffff": alias[n]=alias.get(b,b)

    def wire(n):
        n = alias.get(n,n)
        if n in leaves:
            return leaves[n]
        slot = allocated[n]
        if holder[slot] != n:
            raise ValueError(f'n{n} overwritten in temporary {slot}')
        return f'tmp{slot}'

    if {int(k):v for k,v in record['roots'].items()} != {k:alias.get(n,n) for k,n in root.items()}:
        raise ValueError('schedule roots differ from emitted equations')
    if {int(k):v for k,v in record['seeds'].items()} != {k:int(v[4:],16) for k,v in seed.items()}:
        raise ValueError('schedule seeds differ from emitted reset')
    results = {}
    def solve(name, code, proof):
        source = folder/(name+'.sv')
        source.write_text(code)
        log = folder/(name+'.log')
        script = f'read_verilog -sv {source.name}; hierarchy -check -top bio_sampled; proc; flatten; opt; memory; opt; techmap; opt -full; check -assert; sat -timeout 60 {proof} -show-inputs -dump_json {name}-cex.json'
        start = time.monotonic()
        with log.open('w') as f:
            child=subprocess.Popen(['timeout','120',yosys,'-p',script],cwd=folder,stdout=f,stderr=f)
            _,status,usage=os.wait4(child.pid,0)
            child.returncode=os.waitstatus_to_exitcode(status)
        msgs=log.read_text()
        size=re.findall(r'with (\d+) variables and (\d+) clauses',msgs)
        status='PASS' if child.returncode==0 and 'SUCCESS!' in msgs else 'COUNTEREXAMPLE' if 'model found: FAIL' in msgs else 'TIMEOUT' if child.returncode==124 or 'timed out' in msgs else 'ERROR'
        results[name]=dict(status=status,wall_seconds=round(time.monotonic()-start,3),peak_rss_kib=usage.ru_maxrss,
                           variables=int(size[-1][0]) if size else None, clauses=int(size[-1][1]) if size else None)
        return status=='PASS'

    equations = defaultdict(set)
    operands = defaultdict(lambda:defaultdict(list))
    writes = defaultdict(lambda:defaultdict(list))
    for i,stage in enumerate(stages):
        node,dest,unit=stage["node"],stage["slot"],stage["op"]
        rhs = eqs[node]
        argids = list(map(int,re.findall(r'\bn(\d+)',rhs)))
        assert len(argids) in (2,3) and node not in allocated
        argpins = iter(f'{unit}_in{j}' for j in range(len(argids)))
        equations[unit].add(re.sub(r'\bn\d+',lambda _:next(argpins),rhs))
        for j,src in enumerate(argids):
            operands[(unit,j)][wire(src)].append(i)
        writes[dest][unit].append(i)
        holder[dest]=node
        allocated[node]=dest
    assert set(writes)==set(range(record['temporary_words']))
    final={reg:wire(n) for reg,n in root.items()}
    # Each result net is proved for unconstrained inputs against every expression
    # it implements. A name or claimed opcode alone supplies no theorem.
    for unit,terms in equations.items():
        arity=sum(u==unit for u,j in operands)
        ports=','.join(f'{unit}_in{i}' for i in range(arity))
        actual=re.search(rf'wire \[31:0\] result_{unit} = ([^;]+);',rtl)[1]
        body=f'module bio_sampled(input [31:0] {ports}, output ok); wire [31:0] dut={actual};\n'
        for i,term in enumerate(sorted(terms)):
            body+=f'wire [31:0] e{i}={term};\n'
        cond=' && '.join(f'dut==e{i}' for i in range(len(terms)))
        solve('unit-'+unit,body+f'assign ok={cond}; endmodule','-prove ok 1')
    units=sorted(equations)
    topo_checks=sum(len(group) for group in operands.values())
    if all(v['status']=='PASS' for v in results.values()):
        def select(groups, lhs, default):
            body=f'case(phase)\n'
            for value, phases in groups.items():
                body+=','.join(map(str,phases))+f': {lhs} = {value};\n'
            return body+f'default: {lhs} = {default}; endcase\n'

        # Instrument a copy. Only the already-checked operator result is cut.
        source=rtl.replace(');',',output ok, input [31:0] '+','.join('cut_'+u for u in units)+');',1).rsplit('endmodule',1)[0]
        for u in units:
            source=re.sub(rf'(wire \[31:0\] result_{u} = )[^;]+;',rf'\g<1>cut_{u};',source)
        # In a consuming phase the actual input of each operator must be the golden
        # DAG operand for every valuation of all live words and temporaries.
        extra=''
        checks=[]
        for (u,j),groups in operands.items():
            chk=f'port_{u}_{j}'
            by_expr={f'({u}_in{j} == {v})':ph for v,ph in groups.items()}
            extra+=f'reg {chk}; always @* '+select(by_expr,chk,"1'b1")
            checks.append(chk)
        route=source+extra+'assign ok='+' && '.join(checks)+'; endmodule'
        # DFF Qs are arbitrary on the first SAT timestep.
        solve('routing',route,'-seq 1 -prove ok 1')
        if results['routing']['status']=='PASS':
            # Independent transition on the concrete state for any previous Q,
            # including cancellation at an arbitrary in-flight edge.
            advance='(!active && sample_enable)'
            commit=f'(active && phase=={count})'
            expr={'phase':f'restart || {advance} ? 0 : active && phase!={count} ? phase+1\'b1 : phase',
                  'active':f'!restart && ({advance} || (active && phase!={count}))',
                  'snapshot':f'restart ? 0 : {advance} ? sampled_gpio : snapshot'}
            for out in ('pad_data','pad_oe'):
                word=int(re.search(rf'{out} <= state\[(\d+) \+: 32\]',golden)[1])//32
                value=re.search(rf"{out} <= (32'h[0-9a-f]+)",golden)[1]
                expr[out]=f'restart ? {value} : {advance} ? state{word} : {out}'
            for reg,v in final.items():
                expr[f'state{reg}']=f'restart ? {seed[reg]} : {commit} ? {v} : state{reg}'
            extra=''
            for dst,groups in writes.items():
                mux=f'next_tmp{dst}'
                extra+=f'reg [31:0] {mux}; always @* '+select({'cut_'+u:p for u,p in groups.items()},mux,f'tmp{dst}')
                expr[f'tmp{dst}']=f'restart ? 0 : active ? {mux} : tmp{dst}'
            for q,v in expr.items():
                width=max(1,count.bit_length()) if q=='phase' else 1 if q=='active' else 32
                extra+=f'reg [{width-1}:0] expected_{q}; always @(posedge clk) expected_{q}<= {v};\n'
            shell=source+extra+'assign ok='+' && '.join(f'{q}==expected_{q}' for q in expr)+'; endmodule'
            solve('transition',shell,'-seq 2 -prove-skip 1 -prove ok 1')
    report=dict(status='PASS' if all(v['status']=='PASS' for v in results.values()) and 'transition' in results else 'UNPROVED',
                operator_steps=count, operand_groups=topo_checks, minimum_spacing=count+2, partitions=results,
                reference_sha256=hashlib.sha256(reference.read_bytes()).hexdigest(), core_sha256=hashlib.sha256(rtl.encode()).hexdigest(),
                scope='Initialized sample transfer vs the emitted combinational cut RTL, any input words and reset at any clock; phase counter and strobe spacing compose the steps.')
    (folder/'result.json').write_text(json.dumps(report,indent=2)+'\n')
    print(report['status'],folder,flush=True)
    return report['status']=='PASS'


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('yosys',type=Path)
    p.add_argument('reference',type=Path)
    p.add_argument('deployed',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    sys.exit(not check(a.yosys.resolve(),a.reference,a.deployed,a.out))
