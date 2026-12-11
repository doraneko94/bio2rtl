"""Yosys miter between the guarded event rows and the shared word/decision circuit.

One active scheduler step, with arbitrary preceding state, history and pad inputs.
Check pad inductive invariants at reset and on every update before using them.
"""
import argparse
import json
from pathlib import Path
import subprocess


def word(e, operand):
    tag = e[0]
    if tag in ("REG", "SCHED_REG"):
        return "q_" + e[1]
    if tag == "GPIO_INPUT":
        return "gpio"
    if tag == "CONST":
        return f"32'h{int(e[1]) & 0xffffffff:x}"
    if tag == "BIT_VALUE":
        return f"(({operand(e[1])} >> {e[2]}) & 32'd1)"
    if tag == "EQ_CONST":
        return f"({operand(e[1])} == 32'd{e[2]})"
    op, args = (e[1], e[2]) if tag == "OP" else (tag, e[1:])
    a,b = map(operand, args[:2])
    if op in ("SHL","SHR"):
        b = f"({b} & 31)"
    if op in ("SLT", "NOT_SLT"):
        a,b = f"$signed({a})", f"$signed({b})"
    sym = {"ADD":"+","SUB":"-","AND":"&","OR":"|","XOR":"^","EQ":"==","NE":"!=",
           "ULT":"<","UGE":">=","SLT":"<","NOT_SLT":">=","SHL":"<<","SHR":">>"}[op]
    return f"({a} {sym} {b})"


def miter(report, fault):
    rel = report['functions']['evidence']['event_relation']
    f = report['architecture']['fsmd']
    pad = report['allocation']['event_pad_interface']['pads']
    regs = {s['id']: s for s in rel['state']}
    sched = {s['id']:s for s in rel['scheduler']}
    lines = ["module top(input [31:0] gpio," +
             "".join(f"input [{s['width']-1}:0] q_{k}," for k,s in regs.items()) +
             "".join(f"input q_{k}," for k in sched) + "output ok);"]
    def emit(n,v,size=1):
        lines.append(f"wire [{size-1}:0] {n} = {v};")
        return n
    def ref(e):
        return word(e,ref)
    for p in rel["predicates"]:
        emit("r"+p["id"],ref(p["expression"]))
    for side, dets, slots in [('r',rel['detectors'],rel['scheduler'])]:
        for det in dets:
            pin = det['input_bit']
            if det['kind'] == 'QUALIFIED_INPUT_EDGE':
                hist, = [s['id'] for s in slots if s['role']=='EDGE_HISTORY_AUX' and s['input_bit']==pin]
                high = int(det['edge']=='RISE')
                before = 1-high
            else:
                hist,high,before = det['phase_state'],det['phase_after'],det['phase_before']
            cond = [f"(q_{hist} == {before})", f"(gpio[{pin}] == {high})"]
            cond += [f"(gpio[{q['bit']}] == {q['level']})" for q in det['qualifiers']]
            emit(side+det['event_id']," && ".join(cond))
    schedule=f['scheduler_circuit']
    for name,dt in schedule['detect'].items():
        hist=f"q_{dt['history']}"
        if fault=='event-order':
            hist=f"gpio[{dt['input_bit']}]"
        cond=[f"({hist} == {dt['before']})", f"(gpio[{dt['input_bit']}] == {dt['after']})"]
        cond.extend(f"(gpio[{i}] == {v})" for i,v in dt['qualify'])
        emit("n"+name," && ".join(cond))
    def cube(cs):
        return " && ".join(cs) or "1'b1"
    def cls(c):
        return cube(["r"+s for s in c["required_detectors"]]+["!r"+s for s in c["forbidden_detectors"]])
    classes={c["event_class"]:emit("rc"+str(i),cls(c)) for i,c in enumerate(rel["classes"])}
    for i,n in enumerate(f["words"]):
        expr=word(n,lambda k:f"w{k}")
        if fault=='old-state' and n==['REG','G_DATA']:
            expr="gpio"
        emit(f"w{i}",expr,32)
    for k,v in f['predicates'].items():
        emit("n"+k,f"w{v} != 0")
    emit("b0","0")
    emit("b1","1")
    for k,(v,lo,hi) in sorted(f['decisions'].items(),key=lambda t:int(t[0])):
        emit("b"+k,f"n{v} ? b{hi} : b{lo}")
    checks=[f"({v} == b{f['classes'][k]})" for k,v in classes.items()]
    for k,s in sched.items():
        ns=schedule['bank'][k]
        assert ns['reset']==s['initial_value']
        src=dest="q_"+k
        if s['maintenance']=='CAPTURE_GPIO_INPUT':
            src=f"gpio[{s['input_bit']}]"
        else:
            for dt in rel['detectors']:
                if dt.get('phase_state')==k:
                    src=f"r{dt['event_id']} ? {dt['phase_after']} : ({src})"
        u=ns['update']
        if 'capture_bit' in u:
            dest=f"gpio[{u['capture_bit']}]"
        else:
            for det,level in u['hold_unless'].items():
                dest=f"n{det} ? {level} : ({dest})"
        checks.append(f"(({src}) == ({dest}))")
    # Combinational miter for every bit in every D word. Preserve simultaneous writes.
    inhibit = None
    if fault == 'simultaneous':
        active = ["b" + str(f["classes"][c["event_class"]]) for c in rel["classes"]
                  if len(c["required_detectors"]) > 1]
        assert active, "fixture must have a class with concurrent detector outputs"
        inhibit = emit("coincident", " || ".join(active))
    for k,s in regs.items():
        reg=f['registers'][k]
        mask=rel['initialization']['gpio_mask_constant'] if s['kind']=='GPIO' else (1<<s['width'])-1
        assert mask==reg['mask'] and s['reset']==reg['reset']
        source=[u for u in rel["updates"] if u["target"]==k]
        ref_value="q_"+k
        for j,u in enumerate(source):
            enables=[classes[u["event"]]] + [("" if g["polarity"] else "!")+"r"+g["basis"] for g in u["guard"]]
            ref_value=emit(f"r_{k}_{j}",f"({cube(enables)}) ? {ref(u['next'])} : {ref_value}",32)
        actual="q_"+k
        for j,u in enumerate(reg['writes']):
            guard="0" if fault=='missing-condition' and k=='G_DATA' and j==0 else f"b{u['enable']}"
            if inhibit:
                guard = f"({guard} && !{inhibit})"
            actual=emit(f"n_{k}_{j}",f"{guard} ? w{u['data']} : {actual}",32)
        emit("d_"+k,f"({actual} & 32'h{mask:08x})",32)
        checks.append(f"(d_{k} == ({ref_value} & 32'h{mask:08x}))")
    # Pad cells independently decoded from the package pin numbers. Invariants
    # are local base and step obligations, never assumptions for word equivalence.
    changed=False
    for p in pad:
        i=p['bit']
        d,en=f"d_G_DATA[{i}]", f"d_G_DIR[{i}]"
        signals={"GND":"1'b0","3V3":"1'b1",f"G_DIR.Q[{i}]":en,f"G_DATA.Q[{i}]":d}
        active, data="1'b0","1'b0"
        for u in p['packages']:
            pins=u['pins']
            part = u['part']
            # Independent package drawings for the selected first lane and legacy DBV.
            controls = {
                'SN74HC04N': ('invert', 1, 2, 7, 14),
                'TC74HC07AP': ('open_drain', 1, 2, 7, 14),
                'SN74HC125N': ('tristate', 2, 3, 7, 14),
                'SN74LVC1G04': ('invert', 2, 4, 3, 5),
                'SN74LVC1G07': ('open_drain', 2, 4, 3, 5),
                'SN74LVC1G125': ('tristate', 2, 4, 3, 5),
            }
            kind, ain, y, ground, vcc = controls[part]
            assert (pins[str(ground)], pins[str(vcc)]) == ('GND', '3V3')
            a, out = signals[pins[str(ain)]], pins[str(y)]
            if kind == 'invert':
                assert out not in signals
                signals[out] = f"!{a}"
            else:
                assert out == p['sense']
                if kind == 'tristate':
                    active, data = f"!({signals[pins['1']]})", a
                else:
                    active, data = f"!({a})", "1'b0"
                    if fault == 'active-high':
                        active, data, changed = "1'b1", a, True
                    if fault == 'inverted-enable':
                        active, changed = a, True
        assumptions=[]
        for k,field in [('G_DATA','fixed_data'),('G_DIR','fixed_enable')]:
            fixed=p[field]
            if fixed is None:
                continue
            v=int(fixed)
            assert (regs[k]['reset'][1]>>i)&1==v
            old=f"(q_{k}[{i}] == {v})"
            checks.append(f"(!{old} || d_{k}[{i}] == {v})")
            assumptions.append(old)
        checks.append(f"(!({cube(assumptions)}) || (({active}) == {en} && (!{en} || ({data}) == {d})))")
    if fault in ('inverted-enable','active-high'):
        assert changed
    return "\n".join(lines+["assign ok = "+" && ".join(checks)+"; endmodule"])


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('folder','yosys'):
        p.add_argument(arg,type=Path)
    p.add_argument('--fault',choices=['old-state','missing-condition','event-order','simultaneous','active-high','inverted-enable'])
    a=p.parse_args()
    folder=a.folder.resolve()
    text=miter(json.loads((folder/'report.json').read_bytes()),a.fault)
    stem="event-"+(a.fault or "transfer")
    (folder/(stem+".v")).write_text(text)
    mode='-falsify' if a.fault else '-verify'
    with (folder/(stem+".log")).open('w') as log:
        subprocess.run([a.yosys.resolve(),'-p',f'read_verilog {stem}.v; prep -top top; check -assert; sat -timeout 90 {mode} -prove ok 1'],cwd=folder,stdout=log,check=True)
    expected='model found: FAIL' if a.fault else 'no model found: SUCCESS'
    assert expected in (folder/(stem+'.log')).read_text()
    print(stem,'counterexample' if a.fault else 'PASS')
