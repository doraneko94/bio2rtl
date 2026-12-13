"""Damage four distinct links of the partitioned proof on the frozen extrema BIO."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
from partition import checkpoints, run

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("yosys","original","output"):
        p.add_argument(key,type=Path)
    a=p.parse_args()
    original=json.loads((a.original/"report.json").read_bytes())
    for label in ("functional-cell","boundary","residual","next-state"):
        r=deepcopy(original)
        view=r["architecture"]["functional_netlist"]
        nodes=view["nodes"]
        g=next(g for g in r["architecture"]["groups"] if g["parameters"].get("cell")=="priority_min")
        root="n"+str(g["root"])
        if label=="functional-cell":
            nodes[root]["spec"]["equation"][2]="q"
        elif label=="boundary":
            target,_=next(checkpoints(r,1))
            w=next(w for w in view["connections"] if w["to"]=="n"+str(target) and w["input"]=="a")
            w["from"]=next(k for k,n in nodes.items() if n["spec"] and n["spec"].get("op")=="literal" and n["spec"]["value"]==0)
        elif label=="residual":
            next(n for n in nodes.values() if n["spec"] and n["spec"].get("op")=="or")["spec"]["op"]="and"
        else:
            dst="w"+str(g["parameters"]["state_word"])
            w=next(w for w in view["connections"] if w["to"]==dst and w["input"]=="D")
            w["from"],w["output"]=dst,"Q"
        folder=a.output/label
        folder.mkdir(parents=True,exist_ok=True)
        (folder/"report.json").write_text(json.dumps(r))
        evidence=run(folder,a.yosys.resolve(),stride=1)
        counterexamples=[x["obligation"] for x in evidence["obligations"] if x["status"]=="COUNTEREXAMPLE"]
        assert evidence["status"]=="UNPROVED" and counterexamples, label
        print(label,counterexamples,flush=True)

if __name__=="__main__":
    main()
