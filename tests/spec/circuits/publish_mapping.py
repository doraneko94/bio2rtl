"""Export compact public examples from the offline circuit replay."""
import argparse
import json
from pathlib import Path
import re
from shutil import copyfile
import xml.etree.ElementTree as ET


def read(path):
    return json.loads(path.read_bytes())


def diagrams(page):
    parts = [svg for svg in re.findall(r"(<svg\b.*?</svg>)", page, re.DOTALL)
             if "<title>Direct functional cell ports</title>" in svg]
    assert parts
    if len(parts)==1:
        return parts[0]
    # Preserve the Rust renderer's port labels and wires on every sheet.
    y=width=0
    stack=[]
    for svg in parts:
        root=ET.fromstring(svg)
        w,h=map(int,root.get("viewBox").split()[2:])
        stack.append(svg.replace("<svg ",f'<svg y="{y}" ',1))
        width=max(width,w)
        y+=h+12
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {y}"><title>Functional port sheets</title>'+''.join(stack)+'</svg>'


def export_case(run, key, out):
    folder=run/key
    out.mkdir(exist_ok=True)
    for f in ("report.html","report.json","architecture.svg"):
        copyfile(folder/f,out/f)
    source=run/"input"/key/"program.dis"
    copyfile(source,out/"program.dis")
    page=(out/"report.html").read_text()
    (out/"functional.svg").write_text(diagrams(page))
    for part, svg in package_drawings(page, read(out/"report.json")).items():
        (out/(part+".svg")).write_text(svg)


def package_drawings(page, report):
    drawings = {}
    blocks = re.split(r"<details[^>]* data-configuration='(\d+)'[^>]*>",page)
    for index, detail in zip(blocks[1::2], blocks[2::2]):
        config=report["allocation"]["configurations"][int(index)]
        if config.get("implementation") != "Functional cell pin mapping" or len(config["devices"])!=1:
            continue
        for svg in re.findall(r"(<svg\b.*?</svg>)",detail,re.DOTALL):
            if "<title>Numbered package terminals and shared nets</title>" in svg:
                drawings[next(iter(config["devices"]))]=svg
                break
    return drawings



def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("run",type=Path)
    p.add_argument("evidence",type=Path)
    p.add_argument("dest",type=Path)
    args=p.parse_args()
    args.dest.mkdir(exist_ok=True,parents=True)
    cases=read(args.evidence/"evaluation.json")["cases"]
    def report(key):
        return read(args.run/key/"report.json")
    for key,name in (("held-out/11","extrema"),("held-out/9","credits")):
        export_case(args.run, key, args.dest / name)
    lines=["# Functional mapping examples","",
           "[Two six-bit extrema registers · full circuit](extrema/functional.svg) · [HTML](extrema/report.html) · [JSON](extrema/report.json) · [Machine input](extrema/program.dis)","",
           "[Credit controller · full circuit](credits/functional.svg) · [SN74LVC1G08 pins](credits/SN74LVC1G08.svg) · [AVR32DA28 pins](credits/AVR32DA28.svg) · [HTML](credits/report.html) · [JSON](credits/report.json) · [Machine input](credits/program.dis)","",
           "The extrema circuit has separate minimum and maximum update equations and a common load signal. In the credit controller the two-input gates and the programmable LUTs can use different cut boundaries. Each partial placement identifies its original word nets, package, numbered pins and residual operations. Original BIO startup, board timing and electrical qualification are assessed independently.","",
           "| Input and overview | Functional cells selected in the executable cover | Initialized sampled state and pads |",
           "|---|---|---|"]
    focus={"divider4":"Divider by four","parallel":"Periodic output and two counters","independent/1":"Six-bit conditional capture",
           "pwm":"Variable duty","window":"Save and clear","independent/4":"Right-shift history",
           "independent/11":"Phase-gated right-shift receiver","independent/6":"Bidirectional saturating inventory","development/6":"Retriggered pulse","development/7":"Interlocked PWM",
           "meter":"Pulse width","development/8":"Serial receiver and result hold","i2c":"I²C GPIO expander","filter":"4,076-byte filter"}
    for key,label in focus.items():
        record=cases[key]
        svg=key.replace("/","-")+".svg"
        copyfile(args.run/key/"architecture.svg",args.dest/svg)
        cells=", ".join(f"{k} ×{v}" for k,v in record["selected_cells"].items())
        if not cells:
            cells="Event view" if not record["executable_nodes"] else "Residual word circuit"
        lines.append(f"| [{label}]({svg}) | {cells} | {record['initialized_graph_check']} |")
    lines+=["","The table counts substitutions in one selected cover. Functions in the event view, older higher-level recognizers and alternative product covers have their own evidence. A retired-read circuit can show a shift equation while the clock-to-pin relation remains open.","",
            "Regenerate either full example with `bio2rtl spec program.dis -o build/report`. The offline executable produces HTML, JSON and the overview SVG. The linked functional SVG exports the direct port drawing embedded in that HTML.","",
            "[Measured results for all 44 inputs, frozen unit scores and reproduction commands](../../research-questions/functional-mapping/README.md)"]
    (args.dest/"README.md").write_text("\n".join(lines)+"\n")
    for name,i in (("guard-factorization",5),("word-invariant",8),("event-boundary",2),("stateful-provider",11)):
        key=f"held-out/{i}"
        r=report(key)
        selected=[t for t in r["architecture"]["groups"] if t["parameters"].get("selected")]
        payload=dict(case=key,source_scope=r["functions"]["model"],source_residual=r["functions"]["residual"],
                     cells=selected,results=cases[key],placements=[
                         dict(parts=c["devices"],assignments=c["assignments"],unassigned=c["unassigned"])
                         for c in r["allocation"]["configurations"] if c.get("implementation")=="Functional cell pin mapping"])
        (args.evidence/name).mkdir(exist_ok=True)
        (args.evidence/name/"actual.json").write_text(json.dumps(payload,sort_keys=True,indent=2)+"\n")

    large=args.evidence/"filter"
    large.mkdir(exist_ok=True)
    copyfile(args.run/"input/scale/filter/4096/program.dis",large/"program.dis")
    log=args.run/"filter/architecture-proof.log"
    actual=dict(results=cases["filter"])
    if log.exists():
        matches=re.findall(r"Solving problem with (\d+) variables and (\d+) clauses",log.read_text())
        if matches:
            actual["last_sat_problem"]=dict(zip(("variables","clauses"),map(int,matches[-1])))
    (large/"actual.json").write_text(json.dumps(actual,indent=2,sort_keys=True)+"\n")


if __name__=="__main__":
    main()
