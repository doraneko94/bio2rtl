"""Compare emitted peripheral transactions / assembled SM words to the source C."""
import argparse
import ctypes
import hashlib
import json
from pathlib import Path
import random
import subprocess


def machine(out, folder, text, assembler):
    name = "pio-" + hashlib.sha256(text.encode()).hexdigest()
    src = folder / (name + ".pio")
    assert src.read_text() == text
    words = out / (name + ".json")
    subprocess.run([assembler, "-o", "json", src, words], check=True)
    return [int(i["hex"], 16) for i in json.loads(words.read_text())["programs"][0]["instructions"]]


def mix_model(out, folder, cfg, assembler):
    initials = []
    programs = {}
    for a in cfg["assignments"]:
        if a.get("peripheral") not in ("PIO conditional register", "PIO counter"):
            continue
        lane=4*a["block"]+a["sm"]
        programs[lane]=machine(out,folder,a["program"],assembler)
        initials.append(f'[{4*a["block"]+a["sm"]}]={a.get("initial_x",a["initial"])}u')
    init = ",".join(initials) or "0"
    code = ",".join(f"[{i}]={{"+",".join(map(str, words))+"}" for i,words in programs.items()) or "{0}"
    return f"""
#include <stdint.h>
#include <stdlib.h>
static uint32_t x[12]={{{init}}};
static unsigned const instructions[12][32]={{{code}}};
uint32_t cut_field(uint32_t v,unsigned s,unsigned w) {{
    return (v>>s)&(UINT32_MAX>>(32-w));
}}
static uint32_t execute(unsigned block,unsigned sm,unsigned enable,uint32_t d,unsigned words) {{
    uint32_t osr=0,y=0,isr=0,tx[2]={{enable,d}},*reg=&x[4*block+sm];
    unsigned head=0,pc=0;
    for(unsigned i=0;i<12;i++) {{
        unsigned op=instructions[4*block+sm][pc++];
        if (op==0x80a0 && head<words) osr=tx[head++];
        else if (op==0x6041) {{ y=osr&1; osr>>=1; }}
        else if (op==0xa047) y=osr;
        else if (op==0xa027) *reg=osr;
        else if (op==0xa0c1) isr=*reg;
        else if (op==0xa0c9) isr=~*reg;
        else if ((op&0xffe0)==0x40) {{if ((*reg)-- != 0) pc=op&31;}}
        else if ((op&0xffe0)==0x20) {{if (!*reg) pc=op&31;}}
        else if (op<32) pc=op;
        else if (op==0x8020 && head==words) return isr;
        else if ((op&0xffe0)==0x60) {{if (!y) pc=op&31;}}
        else abort();
    }}
    abort();
}}
uint32_t cut_hold(unsigned b,unsigned sm,unsigned en,uint32_t d) {{return execute(b,sm,en,d,2);}}
uint32_t cut_packet(unsigned b,unsigned sm,uint32_t packet) {{return execute(b,sm,packet,0,1);}}
"""


def capture_model(out, folder, cfg, assembler):
    a = cfg["assignments"][0]
    instructions = machine(out, folder, a["program"], assembler)
    mapping = {int(b): p for b, p in a["gpio_bio_to_pico"].items()}
    base, n = a["output_base"], a["out_count"]
    pc, x = a["entry_offset"], a["initial_x"]
    def advance(pins):
        nonlocal pc, x
        physical = sum((pins >> b & 1) << p for b, p in mapping.items() if p < base)
        assert instructions[pc:pc+2] == [0x2000, 0x2080]
        pc += 2
        published = None
        for _ in range(12):
            op = instructions[pc]
            if op == 0x2000:
                assert published is not None
                return sum((published >> (p-base) & 1) << b for b,p in mapping.items() if base <= p < base+n)
            pc = (pc+1) % len(instructions)
            if op == 0xa0e0: osr = physical >> 1
            elif op == 0xa001: published = x
            elif op == 0x6041: y,osr = osr&1,osr>>1
            elif op == 0xa027: x=osr
            elif op & 0xffe0 == 0x60:
                if not y: pc=op&31
            elif op < 32: pc=op
            else: raise ValueError(hex(op))
        raise AssertionError("SM failed to return to WAIT")
    return advance


def check(folder, out, cfg, src, case, assembler, index):
    method = cfg["implementation"]
    module = out / f"sample-{index}.so"
    cmd = ["cc","-O2","-fPIC","-shared","-DHOST","-DBIO_HOST_TEST",f"-DAPP={case}",str(src)]
    mixed = method == "Sampled circuit partition"
    if mixed:
        model = out / f"model-{index}.c"
        model.write_text(mix_model(out,folder,cfg,assembler))
        cmd.extend([model, folder/cfg["pico_sdk_startup_c"]])
    subprocess.run([*cmd,"-o",module],check=True)
    lib = ctypes.CDLL(str(module))
    lib.reference_step.argtypes=[ctypes.c_uint32]
    lib.reference_step.restype=ctypes.c_uint32
    if mixed:
        lib.bio_step.argtypes=[ctypes.c_uint32]
        lib.bio_output.restype=ctypes.c_uint32
    else:
        step=capture_model(out,folder,cfg,assembler)
    rng=random.Random(7765)
    seq=[0]*64+[1]*257+[i for _ in range(2) for i in range(256)]+[rng.getrandbits(32) for _ in range(8192)]
    prev=0
    for t,pins in enumerate(seq):
        observed=lib.bio_output() if mixed else step(pins)
        assert observed==prev,(case,index,t,pins,observed,prev)
        prev=lib.reference_step(pins)
        if mixed: lib.bio_step(pins)
    return {"method":method,"mode":cfg.get("partition_mode"),"samples":len(seq),"result":"PASS"}


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("suite","reports","output","pioasm"): p.add_argument(key,type=Path)
    args=p.parse_args()
    results={}
    for app in json.loads((args.suite/"expected.json").read_text()):
        case=app["id"]
        folder=args.reports.resolve()/str(case)
        if not (folder/"report.json").exists(): folder=folder/"analysis"
        r=json.loads((folder/"report.json").read_text())
        dest=args.output.resolve()/str(case)
        dest.mkdir(parents=True,exist_ok=True)
        results[case]=[]
        for index,c in enumerate(r["allocation"]["configurations"]):
            if c["devices"]!={"RP2040":1} or c.get("implementation") not in ("PWM strobe and parallel capture register","Sampled circuit partition"): continue
            results[case].append(check(folder,dest,c,(args.suite/"applications.c").resolve(),case,args.pioasm.resolve(),index))
        print(case,len(results[case]),flush=True)
    (args.output/"exercise.json").write_text(json.dumps(results,indent=2)+"\n")
