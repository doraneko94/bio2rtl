"""Reassemble the extrema example with exchanged registers and stripped labels."""
import argparse
import json
from pathlib import Path
import re
import subprocess

from prove_architecture import prove

p=argparse.ArgumentParser(description=__doc__)
for arg in ("cli","yosys","out"):
    p.add_argument(arg,type=Path)
args=p.parse_args()
cwd=args.out.resolve()
cwd.mkdir(parents=True,exist_ok=True)
fixture=Path("docs/research-questions/functional-mapping/stateful-provider/program.dis")
assembly=[".text",".globl _start","_start:"]
for line in fixture.read_text().splitlines():
    m=re.fullmatch(r"\s*([0-9a-f]+):\s+[0-9a-f]+\s+(.+)",line)
    if not m:
        continue
    address,instruction=m.groups()
    asm=instruction.partition("#")[0].strip()
    asm=re.sub(r"\b([0-9a-f]+) <[^>]*>$",r".L\1",asm)
    asm=re.sub(r"\bx(10|13)\b",lambda m:"x13" if m[1]=="10" else "x10",asm)
    assembly.extend([f".L{address}:",asm])
(cwd/"alternate.S").write_text("\n".join(assembly)+"\n")
def run(*cmd,**kw):
    return subprocess.run(cmd,check=True,cwd=cwd,**kw)
run("riscv64-linux-gnu-as","-march=rv32i","-mabi=ilp32","alternate.S","-o","alternate.o")
run("riscv64-linux-gnu-ld","-m","elf32lriscv","-Ttext=0","--no-relax","-s","alternate.o","-o","alternate")
with (cwd/"unknown.dis").open("w") as out:
    run("riscv64-linux-gnu-objdump","-d","-M","numeric,no-aliases","alternate",stdout=out)
for name,listing in (("original",fixture.resolve()),("alternate-report",cwd/"unknown.dis")):
    run(args.cli.resolve(),"spec",listing,"-o",name)
def report(k):
    return json.loads((cwd/k/"report.json").read_bytes())
def bindings(r):
    return {g["kind"]:(g["width_bits"],g["parameters"]["state_word"])
            for g in r["architecture"]["groups"] if g["parameters"].get("selected") and g["kind"] in ("min_hold","max_hold")}
a,b=map(report,("original","alternate-report"))
left,right=map(bindings,(a,b))
assert a["machine_sha256"]!=b["machine_sha256"] and left.keys()==right.keys()=={"min_hold","max_hold"}
assert all(w==right[k][0]==6 and i!=right[k][1] for k,(w,i) in left.items())
assert prove(cwd/"alternate-report",args.yosys.resolve(),functional=True)=="PASS"
print(left,right,"PASS")
