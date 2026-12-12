"""Cutpoint induction on a pair of serialized word DAGs. No guessed equality
enters a later obligation until its full value and range have been proved."""
import argparse
import hashlib
import json
import os
import re
import subprocess
import time
from pathlib import Path

from prove import miter
from prove_architecture import verilog, publish_proof


def masked_checkpoints(r, stride):
    source = r["functions"]["evidence"]["word_transfer"]["nodes"]
    nodes = r["architecture"]["functional_netlist"]["nodes"]
    last = 0
    for idx, node in enumerate(source):
        if idx < last + stride or node["op"] != "Binary" or node["args"][0] != "and":
            continue
        if "n"+str(idx) not in nodes:
            continue
        for arg in node["args"][1:]:
            mask = source[arg]
            if mask["op"] == "Constant" and mask["args"].bit_count() > 1:
                yield idx, mask["args"]
                last = idx
                break


def checkpoints(r, stride):
    """Preserve established mask cuts. In a mask-poor graph, seek shared
    word values in topological windows. A correspondence only proposes a SAT
    obligation. The unrestricted 32-bit cut makes no assumption on its range.
    """
    masked = list(masked_checkpoints(r, stride))
    if masked:
        yield from masked
        return
    view = r["architecture"]["functional_netlist"]
    from collections import Counter
    fanout = Counter(e["from"] for e in view["connections"])
    ports = {e["from"] for e in view["connections"]
             if view["nodes"][e["to"]]["kind"] in ("functional cell", "state register")}
    source = r["functions"]["evidence"]["word_transfer"]["nodes"]
    for start in range(0, len(source), stride):
        candidates = []
        for idx in range(start, min(start + stride, len(source))):
            key = f"n{idx}"
            node = source[idx]
            if key not in view["nodes"] or node["op"] != "Binary":
                continue
            arithmetic = node["args"][0] in ("add", "sub", "xor", "shl", "shr", "sar")
            if fanout[key] > 1 or key in ports or arithmetic:
                candidates.append((fanout[key] > 1, key in ports, arithmetic, idx))
        if candidates:
            yield max(candidates)[-1], 0xffffffff


def expose(module, proved, target, iface, preserve_source_bits=False):
    header, body = module.split(");", 1)
    header += (", " + iface if iface else "") + (", output [31:0] observation" if target is not None else "")
    def replace(match):
        idx = int(match[1])
        if idx not in proved:
            return match[0]
        lane, mask = proved[idx]
        shared = f"(cuts[{lane*32}+:32] & 32'h{mask:08x})"
        if preserve_source_bits and mask != 0xffffffff:
            shared += f" | (({match[2]}) & 32'h{0xffffffff ^ mask:08x})"
        return f"wire [31:0] n{idx} = {shared};"
    body = re.sub(r"wire \[31:0\] n(\d+)\s*=([^;]+);", replace, body)
    if target is not None:
        body = body.replace("endmodule", f"assign observation=n{target};\nendmodule")
    return header + ");" + body


def run(folder, yosys, stride=56, timeout=16, per_root=False):
    folder = Path(folder)
    path = folder/"report.json"
    r = json.loads(path.read_bytes())
    view = r["architecture"]["functional_netlist"]
    cut, ports, regs = verilog(view)
    functions = r["functions"]
    transfer = functions["evidence"]["word_transfer"]
    storage = functions["circuits"]["storage"]
    assert set(regs) == {st["word"] for st in storage}
    for st in storage:
        w = "w"+str(st["word"])
        assert view["nodes"][w]["spec"]["initial"] == transfer["initial"][st["word"]]
        if st["role"] in ("pad_enable","pad_data"):
            p = st["role"]
            assert ports[p] == {"published":w,"publish":"Quantum","initialize":"start"}
            assert view["nodes"][p]["spec"]["initial"] == transfer["initial"][st["word"]]
    results, proved = [], {}
    directory = folder/"partition"
    directory.mkdir(exist_ok=True)

    def solve(name, body):
        (directory/"miter.v").write_text(body)
        script = "read_verilog -sv miter.v; prep -top m -flatten; wreduce; opt; techmap; opt -full; check -assert; sat -timeout %d -prove ok 1 -show-inputs -dump_json %s.json" % (timeout,name)
        start = time.monotonic()
        with (directory/(name+".log")).open("w") as log:
            p = subprocess.Popen([yosys, "-p", script], cwd=directory,stdout=log,stderr=subprocess.STDOUT)
            _, status, usage=os.wait4(p.pid,0)
            p.returncode=os.waitstatus_to_exitcode(status)
        log = (directory/(name+".log")).read_text()
        size = re.search(r"with (\d+) variables and (\d+) clauses", log)
        outcome = "PASS" if p.returncode == 0 and "SUCCESS!" in log else "TIMEOUT" if "time out" in log or "timed out" in log else "COUNTEREXAMPLE" if "model found: FAIL" in log else "ERROR"
        results.append(dict(obligation=name,status=outcome,available_boundaries=list(proved) if not name.startswith("wrapper-") else list(wrapper_cuts),
                            variables=int(size[1]) if size else None, clauses=int(size[2]) if size else None,
                            wall_seconds=round(time.monotonic()-start,3),peak_rss_kib=usage.ru_maxrss))
        return outcome == "PASS"

    def check(name, target=None, mask=None, word=None):
        iface = f"input [{32*len(proved)-1}:0] cuts" if proved else ""
        src, harness = miter(path, word, mask, iface, projected=per_root).split("module m(",1)
        body = expose(src,proved,target,iface,preserve_source_bits=per_root) + "\n" + expose(cut,proved,target,iface) + "\nmodule m(" + harness
        return solve(name,body)

    # Checkpoints are numbered in source topological order. Each theorem
    # holds for all previous boundary values in their certified bit boxes.
    proposed = checkpoints(r,stride)
    if per_root:
        # Long independent state updates may share source-order windows. Bound
        # the distance between cuts for each live cone, including the upper
        # source bits that were removed by output-cone slicing.
        nets = functions["circuits"]["nets"]
        selected = {}
        for reg in storage:
            pending = [reg["d"]]
            cone = set()
            while pending:
                n = pending.pop()
                if n in cone:
                    continue
                cone.add(n)
                pending.extend(nets[str(n)]["inputs"])
            candidates = [n for n in sorted(cone) if transfer["nodes"][n]["op"] in ("Binary","Select")
                          and f"n{n}" in view["nodes"]]
            for offset in range(stride-1,len(candidates),stride):
                n=candidates[offset]
                selected[n]=nets[str(n)]["variable_mask"] | nets[str(n)]["fixed_ones"]
        proposed=sorted(selected.items())
    for idx, mask in proposed:
        if check("cut-"+str(idx), idx, mask):
            proved[idx] = len(proved),mask
        else:
            break
    for word in sorted(set(regs) | {i for i,b in enumerate(transfer["invariant"][:19])
                                    if b["possible"] ^ b["ones"] != 0xffffffff}):
        check("word-"+str(word),word=word)
    # Certify the concrete combinational input to the generated pad wrapper.
    # Equal live old words, independent unspecified storage, same GPIO sample.
    keep=fixed=live=0
    for st in storage:
        i=st["word"]
        inv=transfer["invariant"][i]
        variable=inv["possible"] ^ inv["ones"]
        assert st["initial"] & ~variable == inv["ones"]
        keep |= variable << (32*i)
        fixed |= inv["ones"] << (32*i)
        live |= 0xffffffff << (32*i)
    reference=r.get("implementation_models",{}).get("files",{}).get("sampled-circuits.sv")
    if reference is None:
        reference=(folder/"sampled-circuits.sv").read_text()
    mapped={int(a):int(b) for a,b in re.findall(r"^// word-cut (\d+) n(\d+)$", reference, re.M)}
    reference=reference.split("module bio_sampled(",1)[0]
    wrapper_cuts={}
    physical={}
    def dp_check(name, target=None,mask=None,word=None):
        iface=f"input [{32*len(wrapper_cuts)-1}:0] cuts" if wrapper_cuts else ""
        body=expose(reference,physical,mapped[target] if target is not None else None,iface)
        body+="\n"+expose(cut.replace("bio_cut_step","functional_step"),wrapper_cuts,target,iface)
        a_ports=b_ports=",cuts" if iface else ""
        if target is not None:
            a_ports+=",aw"; b_ports+=",bw"
            check=f"aw==bw && ((aw & ~32'h{mask:08x})==0)"
        else:
            inv=transfer["invariant"][word]
            stable=0xffffffff ^ (inv["possible"] ^ inv["ones"])
            check=f"a[{word*32}+:32]==b[{word*32}+:32] && ((a[{word*32}+:32] & 32'h{stable:08x})==32'h{inv['ones']:08x})"
        harness=f"""
module m(input [31:0] pins,input [607:0] s,other,{iface+',' if iface else ''} output ok);
wire [607:0] a,b; wire [31:0] aw,bw;
wire [607:0] old=(s & 608'h{keep:x}) | 608'h{fixed:x};
bio_cut_step ref1({{pins,old | (s & ~608'h{live:x})}},a{a_ports});
functional_step cut1({{pins,old | (other & ~608'h{live:x})}},b{b_ports});
assign ok={check};
endmodule"""
        return solve(name,body+"\n"+harness)

    dp=True
    for idx,(_,mask) in proved.items():
        if idx not in mapped or mapped[idx] in physical:
            continue
        if not dp_check("wrapper-cut-"+str(idx),idx,mask):
            dp=False
            break
        physical[mapped[idx]]=wrapper_cuts[idx]=len(wrapper_cuts),mask
    for word in sorted(regs):
        dp &= dp_check(f"wrapper-d-{word}",word=word)
    publication = "UNPROVED"
    if dp and all(x["status"]=="PASS" for x in results):
        try:
            publish_proof(folder,yosys,r,view,certified_next=(keep,fixed))
            publication = "PASS"
        except (RuntimeError,subprocess.CalledProcessError):
            pass
    status = "PASS" if publication == "PASS" and all(x["status"]=="PASS" for x in results) else "UNPROVED"
    summary = dict(status=status, publication=publication, obligations=results,
                   machine_sha256=r["machine_sha256"], report_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                   scope="Initialized retained-state projection, invariant closure and registered previous-Q pad data/OE")
    (directory/"summary.json").write_text(json.dumps(summary,indent=2)+"\n")
    return summary


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("yosys",type=Path)
    p.add_argument("folder",type=Path)
    p.add_argument("--per-root",action="store_true",help="Partition each state cone and preserve unsliced golden bits at projected cuts")
    args=p.parse_args()
    result=run(args.folder,args.yosys.resolve(),per_root=args.per_root)["status"]
    print(result)
    raise SystemExit(result != "PASS")
