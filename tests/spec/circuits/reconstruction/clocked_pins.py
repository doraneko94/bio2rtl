"""Induction from reset on numbered pins against source transfers and input detectors."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
from event_datapath import word

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/"production"))
from packages import miter


def reference(rel, bank):
    width=32*len(bank)
    lines=[f"module bio_sampled(input clk,rst,step,input [31:0] gpio,output [31:0] data,oe,output [{width-1}:0] bank);"]
    states={s["id"]:s for s in rel["state"]}
    sched={s["id"]:s for s in rel["scheduler"]}
    def ref(e):
        return word(e,ref)
    for row in bank:
        k=row["name"]
        st=states.get(k) or sched[k]
        seed=(st["reset"] if k in states else st["initial_value"])[1]
        assert seed==row['reset'] and row['mask']==(rel['initialization']['gpio_mask_constant'] if st.get('kind')=='GPIO' else (1<<st.get('width',1))-1)
        lines += [f"reg [{st.get('width',1)-1}:0] q_{k};",
                  f"assign bank[{32*row['word']}+:32] = q_{k} ^ 32'd{seed};"]
    for d in rel["detectors"]:
        if d["kind"]=="QUALIFIED_INPUT_EDGE":
            h,=[s["id"] for s in sched.values() if s["role"]=="EDGE_HISTORY_AUX" and s["input_bit"]==d["input_bit"]]
            high=int(d["edge"]=="RISE")
            before=1-high
        else:
            h,high,before=d['phase_state'],d['phase_after'],d['phase_before']
        terms=[f"q_{h}=={before}",f"gpio[{d['input_bit']}] == {high}"]+[f"gpio[{v['bit']}] == {v['level']}" for v in d["qualifiers"]]
        lines.append(f"wire {d['event_id']}="+" && ".join(terms)+";")
    classes={}
    for n,c in enumerate(rel["classes"]):
        terms=c["required_detectors"]+["!"+v for v in c["forbidden_detectors"]]
        classes[c['event_class']]=f"c{n}"
        lines.append(f"wire c{n}="+(" && ".join(terms) or "1'b1")+";")
    for p in rel["predicates"]:
        lines.append(f"wire {p['id']}=({ref(p['expression'])}) != 0;")
    for row in bank:
        k=row["name"]
        lines.append(f"always @(posedge clk) if (rst) q_{k}<=32'd{row['reset']}; else if(step) begin")
        if k in sched:
            s=sched[k]
            if s['maintenance']=='CAPTURE_GPIO_INPUT':
                lines.append(f"q_{k} <= gpio[{s['input_bit']}];")
            else:
                for d in rel['detectors']:
                    if d.get('phase_state')==k:lines.append(f"if ({d['event_id']}) q_{k}<={d['phase_after']};")
        else:
            for u in rel["updates"]:
                if u["target"]!=k:continue
                terms=[classes[u["event"]]]+[("" if g['polarity'] else "!")+g['basis'] for g in u['guard']]
                lines.append(f"if ({' && '.join(terms)}) q_{k}<=({ref(u['next'])}) & 32'd{row['mask']};")
        lines.append("end")
    return "\n".join(lines+["assign data=q_G_DATA; assign oe=q_G_DIR; endmodule"])


def verify(folder, yosys, fault=None, divider_reference=False):
    r=json.loads((folder/"report.json").read_bytes())
    cfg,=[c for c in r['allocation']['configurations'] if c.get('event_bank')]
    bank=cfg['event_bank']
    ref=reference(r['functions']['evidence']['event_relation'], bank)
    pins=miter(cfg['assignments'],fault=='publication',32*len(bank),publication_fault=True,aliases=cfg['shared_registers'],event_bank=bank)
    if divider_reference:
        # Independent translation of the reference assembly's GPIO read-to-read
        # loop. Compare every observed sample including idle and falling levels.
        pins=pins.replace('assign ok =', '''reg prev; reg [1:0] phase; reg published;
always @(posedge clk) begin
 if (rst) begin prev<=0;phase<=0;published<=0;end
 else begin prev<=x[16]; if (x[16] && !prev) begin phase<=phase+2'd1; published<=((phase+2'd1)<2'd2); end end
end
assign ok = (!initialized || (n_GPIO18==published && oe==32'h40000)) && (''').replace('; endmodule','); endmodule')
    if fault=="event-loss":
        bank_hist=next(s for s in bank if s["name"] in {v['id'] for v in r['functions']['evidence']['event_relation']['scheduler']})
        # Freeze a real history D lane at its reset value.
        tag="n_state"+str(bank_hist['word'])+"b0"
        import re
        pins,n=re.subn(rf'({tag} <= rst \? 1\'b0 :) [^;]+;',r"\1 1'b0;",pins)
        assert n==1
    stem="clocked-"+(fault or ("divider-reference" if divider_reference else "induction"))
    (folder/(stem+".sv")).write_text(ref+"\n"+pins)
    mode="-seq 6 -falsify" if fault else "-seq 2 -tempinduct -maxsteps 8 -verify"
    command=f"read_verilog -sv {stem}.sv; prep -top m -flatten; check -assert; sat -timeout 90 {mode} -set-at 1 rst 1 -prove ok 1"
    log=subprocess.run([yosys.resolve(),"-p",command],cwd=folder,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    (folder/(stem+".log")).write_bytes(log.stdout)
    assert log.returncode==0 and (b"model found: FAIL" if fault else b"SUCCESS") in log.stdout,log.stdout[-1800:]
    print(folder.name,stem,"counterexample" if fault else "PASS",flush=True)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder",type=Path);p.add_argument("yosys",type=Path)
    p.add_argument("--fault",choices=["publication","event-loss"]);p.add_argument("--divider-reference",action="store_true")
    a=p.parse_args();verify(a.folder,a.yosys,a.fault,a.divider_reference)
