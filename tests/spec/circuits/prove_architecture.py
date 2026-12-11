"""Rewire serialized logic ports and prove their initialized transfer against the original BIO transfer.

The state miter allows forgotten bits to differ. The second check compares the
initial values and previous-Q data/OE publication with the compiler's sampled wrapper.
"""
import argparse
from collections import defaultdict
from copy import deepcopy
import json
from pathlib import Path
import subprocess

from prove import miter

BINARY = {"and":"&", "or":"|", "xor":"^", "both":"&&", "either":"||",
          "eq":"==", "ne":"!=", "ltu":"<", "add":"+", "sub":"-"}


class ProofTimeout(RuntimeError):
    """The solver reached the limit in the named proof stage."""


def cell_equation(expr, pins):
    if isinstance(expr, str):
        return pins[expr]
    if isinstance(expr, int):
        return f"32'd{expr}"
    op, *args = expr
    args = [cell_equation(a, pins) for a in args]
    if op == "select":
        a, b, c = args
        return f"({a} ? {b} : {c})"
    a, b = args
    if op in ("shl", "shr"):
        direction = "<<" if op == "shl" else ">>"
        return f"({a} {direction} ({b} & 32'd31))"
    return f"({a} {BINARY[op]} {b})"


def verilog(view):
    nodes = view["nodes"]
    inputs = defaultdict(dict)
    for wire in view["connections"]:
        dst, src, name = wire["to"], wire["from"], wire["input"]
        assert dst in nodes and src in nodes and name not in inputs[dst] and wire["width"] > 0
        port = "Q" if src.startswith("w") else "value" if src.startswith("n") else {"start":"seed","Quantum":"tick","retired_read":"tick","gpio_in":"pins"}[src]
        assert wire["output"] == port
        inputs[dst][name] = src
    text = ["module bio_cut_step(input [639:0] state,output [607:0] result);"]
    regs = {}
    for key, n in nodes.items():
        p, spec = inputs[key], n["spec"]
        if key.startswith("w"):
            index = int(key[1:])
            text.append(f"wire [31:0] {key}=state[{32*index}+:32];")
            if "D" not in p:
                assert n["kind"] == "old state input"
                continue
            assert p["initialize"] == "start" and p["update"] == "Quantum"
            rhs = p["D"]
            for port in reversed([k for k in p if k.startswith("enable")]):
                sense = "!" if port.endswith("false") else ""
                rhs = f"({sense}{p[port]} ? {rhs} : {key})"
            for port in (k for k in p if k.startswith("clear=")):
                sense = "!" if port.endswith("false") else ""
                rhs = f"({sense}{p[port]} ? 32'd0 : {rhs})"
            regs[index] = rhs
        elif key.startswith("n"):
            op = spec["op"]
            if op == "functional_cell":
                rhs = cell_equation(spec["equation"], p)
            elif op == "literal":
                rhs = f"32'd{spec['value']}"
            elif op == "sample":
                assert p["sample"] == "gpio_in"
                rhs = "state[608+:32]"
            elif op == "previous":
                rhs = p["old"]
            elif op == "select":
                rhs = f"{p['select']} ? {p['true']} : {p['false']}"
            elif op in ("sar","shr","shl"):
                a = f"$signed({p['a']})" if op == "sar" else p["a"]
                shift = {"sar":">>>", "shr":">>", "shl":"<<"}[op]
                rhs = f"{a} {shift} {p['distance']}[4:0]"
            elif op == "lts":
                rhs = f"$signed({p['a']}) < $signed({p['b']})"
            else:
                rhs = f"{p['a']} {BINARY[op]} {p['b']}"
            text += [f"wire [31:0] raw{key}={rhs};",
                     f"wire [31:0] {key}=(raw{key} & 32'h{spec['variable_mask']:08x}) | 32'h{spec['fixed_ones']:08x};"]
    for i in range(19):
        rhs = regs.get(i, "32'b0")
        text.append(f"assign result[{32*i}+:32]={rhs};")
    text.append("endmodule")
    return "\n".join(text), inputs, regs


def publish_proof(folder, yosys, r, view, prove_ranges=False, certified_next=None):
    """Reset base case and inductive step over both physical pad words and the register bank."""
    body, ports, regs = verilog(view)
    files = r.get("implementation_models",{}).get("files",{})
    reference = files.get("sampled-circuits.sv")
    if reference is None:
        reference = (folder/"sampled-circuits.sv").read_text()
    reference = reference.replace("pad_data, pad_oe);", "pad_data, pad_oe, output [607:0] bank);")
    reference = reference.replace("bio_cut_step evaluate", "assign bank=state; bio_cut_step evaluate")
    if certified_next is not None:
        # Caller has proved both concrete step functions have this common D
        # and preserve the bank invariant for arbitrary initialized old banks.
        signature = "module bio_sampled(input clk,"
        port = "bio_cut_step evaluate({sampled_gpio,state},next_state);"
        assert reference.count(signature)==reference.count(port)==1
        reference = reference.replace(signature, "module bio_sampled(input [607:0] abstract_d, input clk,")
        reference = reference.replace(port,"assign next_state=abstract_d;")
    arch = [body.replace("bio_cut_step", "arch_step"),
            "module m(input clk, rst, tick, input [31:0] pins,output ok);",
            "wire [31:0] data0,enable0; wire [607:0] gold,nxt; reg [607:0] bank;",
            "bio_sampled ref0(clk,rst,tick,pins,data0,enable0,gold); arch_step step({pins,bank},nxt);"]
    if certified_next is not None:
        arch[1]=arch[1].replace("input clk","input [607:0] arbitrary_d,input clk")
        keep, fixed=certified_next
        arch[3]=f"assign nxt=(arbitrary_d & 608'h{keep:x}) | 608'h{fixed:x}; bio_sampled ref0(nxt,clk,rst,tick,pins,data0,enable0,gold);"
    tests = []
    for i in regs:
        slc=f"[{32*i}+:32]"
        value=view["nodes"]["w"+str(i)]["spec"]["initial"]
        arch.append(f"always @(posedge clk) if (rst) bank{slc}<=32'd{value}; else if (tick) bank{slc}<=nxt{slc};")
        tests.append("bank"+slc+"==gold"+slc)
        if certified_next is not None:
            keep,fixed=certified_next
            mask=0xffffffff & ~(keep>>(32*i))
            tests.append(f"(bank{slc} & 32'h{mask:08x}) == 32'h{(fixed>>(32*i)) & mask:08x}")
        elif prove_ranges:
            # Strengthen the inductive conclusion. Both the reset base and the
            # arbitrary-tick step must prove these bits along with full-bank
            # equality. A held word can otherwise start with unreachable high
            # bits in both banks, while the exact D bus projects them away.
            st=next(s for s in r["functions"]["circuits"]["storage"] if s["word"]==i)
            root=r["functions"]["circuits"]["nets"][str(st["d"])]
            stable=lambda net: 0xffffffff & ~(net["variable_mask"] | (value ^ net["fixed_ones"]))
            mask=stable(root)
            if st.get("preserve_write_bus"):
                mask &= stable(r["functions"]["circuits"]["nets"][str(st["write_data"])])
                if st["priority_clear"] is not None:
                    mask &= ~value
            tests.append(f"(bank{slc} & 32'h{mask:08x}) == 32'h{value & mask:08x}")
    for pin, ref in [("pad_data","data0"),("pad_enable","enable0")]:
        index=int(ports[pin]["published"][1:])
        value=view["nodes"][pin]["spec"]["initial"]
        arch.append(f"reg [31:0] {pin}; always @(posedge clk) if (rst) {pin}<=32'd{value}; else if (tick) {pin}<=bank[{32*index}+:32];")
        tests.append(f"{pin}=={ref}")
    arch.append("assign ok=("+") && (".join(tests)+"); endmodule")
    (folder/"architecture-pads.v").write_text(reference+"\n"+"\n".join(arch))
    script = ("read_verilog -sv architecture-pads.v; prep -top m -flatten; "
              "sat -timeout 120 -seq 2 -set-at 1 rst 1 -prove-skip 1 -prove ok 1 -verify; "
              "sat -timeout 120 -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify")
    with (folder/"architecture-pads.log").open("w") as log:
        result = subprocess.run([yosys,"-p",script],cwd=folder,stdout=log,stderr=subprocess.STDOUT)
    if result.returncode:
        out = (folder/"architecture-pads.log").read_bytes()
        if b"proof did time out" in out:
            raise ProofTimeout("pad_induction" if b"no model found: SUCCESS!" in out else "pad_initialization")
        result.check_returncode()

def prove(folder, yosys, mutations=False, functional=False, override=None, sample_rtl=None):
    report = folder / "report.json"
    r = json.loads(report.read_bytes())
    if sample_rtl is not None:
        r.setdefault("implementation_models",{}).setdefault("files",{})["sampled-circuits.sv"] = sample_rtl.read_text()
    view = override or r["architecture"]["functional_netlist" if functional else "logic"]
    if not view or not r["functions"].get("circuits"):
        return "no sampled transfer"
    ref = r["functions"]["evidence"]["word_transfer"]
    storage = r["functions"]["circuits"]["storage"]
    def emit(v):
        body, ports, regs = verilog(v)
        assert set(regs) == {s["word"] for s in storage}
        for s in storage:
            key = "w" + str(s["word"])
            assert v["nodes"][key]["spec"]["initial"] == ref["initial"][s["word"]]
            if s["role"] in ("pad_data","pad_enable"):
                assert ports[s["role"]] == {"published":key,"publish":"Quantum","initialize":"start"}
                assert v["nodes"][s["role"]]["spec"]["initial"] == ref["initial"][s["word"]]
        return body+"\n"+miter(report)
    def check(v, label, positive):
        design = folder / (label+".v")
        design.write_text(emit(v))
        mode = "-verify" if positive else "-falsify -show-inputs -dump_json "+label+".json"
        result = subprocess.run([yosys,"-p", f"read_verilog -sv {design.name}; prep -top m -flatten; techmap; opt -full; sat -timeout 120 -prove ok 1 {mode}"],
                                cwd=folder,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        (folder/(label+".log")).write_bytes(result.stdout)
        if positive and result.returncode and b"proof did time out" in result.stdout:
            raise ProofTimeout("word_transfer")
        assert result.returncode == 0 and (b"SUCCESS!" if positive else b"model found: FAIL") in result.stdout, label
    check(view, "architecture-proof", True)
    publish_proof(folder, yosys, r, view, prove_ranges=functional or override is not None)
    if mutations:
        def inverted_port(e):
            guard = e["input"]
            e["input"] = guard[:guard.index("=")+1]+("false" if guard.endswith("true") else "true")
        def mutation(label, alter):
            altered = deepcopy(view)
            if alter(altered):
                check(altered, label, False)
        def guard(v, role):
            for e in v["connections"]:
                if e["role"] == role:
                    inverted_port(e)
                    return True
            return False
        def shift(v):
            for group in r["architecture"]["groups"] or []:
                if group["kind"]=="serial_shift":
                    for i in group["member_nets"]:
                        n=v["nodes"].get("n"+str(i),{}).get("spec",{})
                        if n.get("op") in ("shr","shl"):
                            n["op"]="shr" if n["op"]=="shl" else "shl"
                            return True
            return False
        def truncate(v):
            reg=next(s for s in storage if s["role"]=="pad_data")
            wire=next(e for e in v["connections"] if e["to"]=="w"+str(reg["word"]) and e["input"]=="D")
            net=v["nodes"][wire["from"]]["spec"]
            mask=net["variable_mask"]
            if mask:
                net["variable_mask"]=mask&(mask-1)
                return True
            return False
        def cell_swap(v):
            for k, node in v["nodes"].items():
                spec=node["spec"] or {}
                if spec.get("cell") in ("priority_max","priority_min"):
                    spec["equation"][2]="q"
                    return True
            return False
        mutation("priority-load-feedback", cell_swap)
        mutation("narrowed-data", truncate)
        mutation("counter-shift-direction", shift)
        mutation("inverted-capture-enable", lambda v: guard(v, "enable"))
        mutation("inverted-synchronous-clear", lambda v: guard(v, "sync_clear"))
        reg = next(s for s in storage if s["role"]=="pad_data")
        dst = "w"+str(reg["word"])
        altered=deepcopy(view)
        wire=next(e for e in altered["connections"] if e["to"]==dst and e["input"]=="D")
        wire["from"]=dst
        wire["output"]="Q"
        check(altered, "disconnected-data", False)
        for label in ("missing-register","old-publication"):
            altered=deepcopy(view)
            if label=="missing-register":
                del altered["nodes"][dst]
            else:
                next(e for e in altered["connections"] if e["to"]=="pad_data" and e["input"]=="published")["from"]=wire["to"]+"-next"
            try:
                emit(altered)
            except (AssertionError,KeyError):
                continue
            raise AssertionError(label+" was accepted")
    return "PASS"


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("yosys",type=Path)
    p.add_argument("folder",nargs="+",type=Path)
    p.add_argument("--mutations", action="store_true")
    p.add_argument("--functional", action="store_true")
    p.add_argument("--sample-rtl", type=Path, help="Compare the independently deployed RTL with the reconstructed graph at reset and each enabled step")
    a=p.parse_args()
    for folder in a.folder:
        result=prove(folder,a.yosys.resolve(),a.mutations,a.functional,sample_rtl=a.sample_rtl)
        print(folder.name,result,flush=True)
        if a.sample_rtl and result != "PASS":
            raise SystemExit(1)
