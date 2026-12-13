"""Check one transaction of each actual assembled worker for arbitrary data with SAT.

WAIT intervals refer to an externally generated low/high strobe. FIFO words
are in order and allowed to complete. No asynchronous or electrical model.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from exercise import machine


def leaves(code, pc, state, conditions, budget, capture):
    if not 0 <= pc < len(code) or budget == 0: raise ValueError((pc,state))
    packets=int(0x6041 in code and not capture)
    op=code[pc]
    x,y,osr,isr,pad,tx=state
    if capture and op==0x2000:
        yield conditions,(pc,x,pad)
        return
    if op==0x8020:
        assert not capture and tx==2-packets
        yield conditions,(pc,x,isr)
        return
    nxt=(pc+1)%len(code)
    test=None
    if op==0xa0e0: osr="pins"
    elif op==0xa001: pad=x
    elif op==0x6041: y,osr=f"({osr} & 1)",f"({osr} >> 1)"
    elif op==0x80a0:
        assert tx<2-packets
        osr="{d[30:0],enable}" if packets else ["{31'b0,enable}","d"][tx];tx+=1
    elif op==0xa027: x=osr
    elif op==0xa047: y=osr
    elif op==0xa0c1: isr=x
    elif op==0xa0c9: isr=f"~({x})"
    elif op<32: nxt=op
    elif (op&0xffe0)==0x60: test=f"({y}==0)"
    elif (op&0xffe0)==0x20: test=f"({x}==0)"
    elif (op&0xffe0)==0x40: test=f"({x}!=0)";x=f"({x}-32'd1)"
    else: raise ValueError(hex(op))
    ns=(x,y,osr,isr,pad,tx)
    if test:
        yield from leaves(code,op&31,ns,conditions+[test],budget-1,capture)
        conditions=conditions+[f"!({test})"]
    yield from leaves(code,nxt,ns,conditions,budget-1,capture)


def proof(a, code):
    capture="capture" in a
    rules=[]
    waits=[i for i,op in enumerate(code) if op==0x2000]
    starts=waits if capture else [0]
    if capture: assert len(starts)==2
    for previous,pc in enumerate(starts):
        x0="q"
        checks=[]
        if capture:
            assert code[pc:pc+2]==[0x2000,0x2080]
            pc+=2
            edge="!pins[0]" if previous and a["capture"]["edge"]=="falling" else "pins[0]" if not previous and a["capture"]["edge"]=="rising" else "1'b0"
            expected=f"({edge} ? (pins >> 1) : q)"
        else:
            op=a["program"].splitlines()[0].split()[-1]
            expected={"bio_packed":"(enable?{1'b0,d[30:0]}:q)","bio_up":"(q+32'd1)","bio_down":"(q-32'd1)","bio_hold":"(enable?d:q)","bio_reload":"(enable?d:(q==0?0:q-32'd1))"}[op]
            if op=="bio_up": x0="~q"
        for cond,(end,x,published) in leaves(code,pc,(x0,"ys","os","isr0","pad0",0),[],32,capture):
            route=" && ".join(cond) or "1"
            if capture:
                post=f"(({published})==q && ({x})=={expected} && {end}==(pins[0]?{waits[1]}:{waits[0]}))"
            else:
                register=f"~({x})" if op=="bio_up" else x
                post=f"(({published})==({expected}) && ({register})==({expected}))"
            checks.append(f"(!({route}) || {post})")
        rules+=checks
    return "module m(input [31:0] q,d,pins,ys,os,isr0,pad0,input enable,output ok);\nassign ok="+" &&\n".join(rules)+"; endmodule\n"


def main():
    p=argparse.ArgumentParser()
    for k in ["folder","out","assembler","yosys"]: p.add_argument(k,type=Path)
    a=p.parse_args()
    out=a.out.resolve(); out.mkdir(parents=True,exist_ok=True)
    seen=set()
    for cfg in json.loads((a.folder/"report.json").read_text())["allocation"]["configurations"]:
        if cfg.get("implementation") not in ("Sampled circuit partition","PWM strobe and parallel capture register"): continue
        for row in cfg["assignments"]:
            prog=row.get("program")
            if not prog or prog in seen: continue
            seen.add(prog)
            stem=hashlib.sha256(prog.encode()).hexdigest()[:12]
            words=machine(out,a.folder,row["program"],a.assembler.resolve())
            (out/(stem+".v")).write_text(proof(row,words))
            with (out/(stem+".log")).open("w") as log:
                subprocess.run([a.yosys.resolve(),"-p",f"read_verilog {stem}.v; prep -top m; sat -prove ok 1 -verify"],cwd=out,stdout=log,stderr=subprocess.STDOUT,check=True)
            print(prog.splitlines()[0], "arbitrary initialized register transaction PASS")
if __name__=="__main__": main()
