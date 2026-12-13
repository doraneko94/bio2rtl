"""Score the frozen applications against independently specified algebraic relations.

IDs here address one frozen test image. They never enter recognition/allocation.
Explicit elementary blocks score when their typed circuit and its ports match.
Compound circuits requiring a human reconstruction score only in the second column.
"""
import argparse
import json
from pathlib import Path
import subprocess
from prove import module

# For each expected unit: credit, cut net ID, independent reference for signal
# at that boundary. S = explicitly exposed primitive or exact published table,
# C = independent equivalence for a compound reconstructed by the reviewer,
# X = identification unavailable. Each list follows the frozen expectation order.
new = {
1:[("S",25,"old12[0] && !p[0]"),("S",30,"(old12[0] && !p[0]) ? ((p>>3)&63) : old10")],
2:[("S",23,"(p&63)>=48"),("S",27,"(p&63)<=17"),("C",31,"(p&63)>=48 ? 1 : (p&63)<=17 ? 0 : old10")],
3:[("S",22,"p&255"),("S",23,"(p&255)>old10"),("C",28,"(p&255)>old10 ? (p&255)-old10 : old10-(p&255)")],
4:[("C",30,"p[0] ? ((old10>>1) | ((p&2)<<6)) : old10"),("S",23,"p[0]")],
5:[("C",34,"(p&1)+((p>>1)&1)+((p>>2)&1)+((p>>3)&1)"),("S",37,"((p&1)+((p>>1)&1)+((p>>2)&1)+((p>>3)&1))>=3")],
6:[("C",45,"(p&3)==1 ? (old12==31 ? 31 : old12+1) : (p&3)==2 ? (old12==0 ? 0 : old12-1) : old12"),("C",30,"(p&3)==1")],
7:[("X",0,"")]*3,
8:[("S",23,"(old10+1)&63"),("S",27,"((old10+1)&63)<(p&63)"),("S",28,"p[6] && (((old10+1)&63)<(p&63))")],
9:[("S",22,"p&3"),("S",23,"(p&3)^old14"),("S",40,"p[2] ? 0 : (((p&3)^old14)==3 ? 1 : old11)"),("C",43,"((((p&3)^old14)==1) && (p[0]!=p[1]))<<16")],
10:[("S",27,"(p&15)^((p&15)>>1)^((p&15)>>2)^((p&15)>>3)")],
11:[("S",29,"!old14[0] && p[0]"),("C",40,"(!old14[0] && p[0]) ? ((old12>>1)|((p&2)<<6)) : old12"),("S",39,"(!old14[0] && p[0]) ? ((old11+1)&7) : old11"),("S",49,"n39==0 ? (n40<<16) : 0")],
12:[("S",34,"(p&15)>((p>>4)&15)"),("C",38,"(p&15)>((p>>4)&15) ? old10+(old10<15) : 0"),("S",27,"p[8]?11:4")]
}
old={
1:[("S",33,"((p&1)+((p>>1)&1)+((p>>2)&1))>=2")],
2:[("S",25,"!old12[0] && p[0]"),("S",30,"(!old12[0] && p[0]) ? ((p>>2)&255) : old10")],
3:[("S",25,"((old10<<1)|(p&1))&15"),("C",28,"n25==15")],
4:[("S",23,"(old10+1)&15"),("S",29,"n23==((p>>1)&15)")],
5:[("X",0,"")]*2,
6:[("S",27,"old12[0] || !p[0]"),("S",39,"(!old12[0] && p[0]) ? ((p>>1)&31) : (old10==0 ? 0 : old10-1)"),("S",42,"n39!=0")],
7:[("S",23,"(old10+1)&31"),("S",33,"n23<((p>>2)&31)"),("S",32,"(p&3)==1")],
8:[("S",45,"!old15[0] && p[0]"),("S",37,"((old11<<1)|p[1])&15"),("C",54,"n45 ? ((old10+1)&3) : old10"),("S",56,"n45 && ((old10&3)==3) ? n37 : old12")],
9:[("S",24,"p[0]!=old12[0]"),("S",27,"p[0]!=p[1]"),("S",38,"p[0]!=old12[0] ? ((p[0]!=p[1]) ? old10+1 : old10-1) : old10")],
10:[("S",23,"(old10+1)&15")],
11:[("S",25,"((p>>1)&31)>old10"),("S",31,"p[0] ? 0 : ((((p>>1)&31)>old10) ? ((p>>1)&31) : old10)")],
12:[("S",31,"((old10<<1)^(old10[7]?29:0)^p)&255"),("C",28,"old10[7]?29:0"),("S",26,"(old10<<1)^p")]
}

def check(item, folder, n, tests, yosys):
    f=folder/"analysis"
    r=json.loads((f/"report.json").read_text())
    g=r["functions"]
    c=g.get("circuits")
    reviewed=[]
    formal=[]
    for unit,(rank,net,expr) in zip(item["units"],tests,strict=True):
        row={"unit":unit,"attribution":rank}
        if rank!="X":
            info=c["nets"][str(net)]
            mask=info["variable_mask"]|info["fixed_ones"]
            row.update(net=net,kind=info["kind"],operation=info["op"],mask=mask,reference=expr)
            formal.append(f"(((n{net} ^ ({expr})) & 32'h{mask:08x})==0)")
        reviewed.append(row)
    if formal:
        # The word-level miter already proved every retained pad/feedback bit
        # of the cut implementation. Check the attached interpretation of the
        # shared net IDs with the independent native application's relation.
        body=module(f/"report.json","m").replace("output [607:0] result","output ok")
        body=body.split("assign result[")[0].split("endmodule")[0]
        guards=[]
        for k,b in enumerate(g["evidence"]["word_transfer"]["invariant"][:19]):
            body+=f"wire [31:0] old{k}=state[{k*32}+:32];\n"
            mask=~(b["ones"]^b["possible"])&0xffffffff
            if mask: guards.append(f"((old{k} & 32'h{mask:08x})==32'h{b['ones']:08x})")
        body+="wire [31:0] p=state[608+:32];\n"
        # Application invariant from its saturating transitions and zero basis.
        if n=="independent" and item["id"]==6: guards.append("old12<=31")
        body+="assign ok=! ("+" && ".join(guards)+") || ("+" && ".join(formal)+"); endmodule\n"
        (f/"unit-audit.v").write_text(body)
        with (f/"unit-audit.log").open("w") as log:
            subprocess.run([yosys,"-p","read_verilog unit-audit.v; prep -top m; techmap; opt; sat -prove ok 1 -verify"],cwd=f,stdout=log,stderr=subprocess.STDOUT,check=True)
    return reviewed

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("out",type=Path)
    p.add_argument("yosys",type=Path)
    a=p.parse_args()
    root=Path(__file__).resolve().parent
    for name,suite,refs in [("independent",root/"independent",new),("development",root.parent/"decomposition",old)]:
        rows={}
        for item in json.loads((suite/"expected.json").read_text()):
            i=item["id"]
            rows[i]=check(item,a.out/name/str(i),name,refs[i],a.yosys.resolve())
        tally={k:sum(q["attribution"]==k for row in rows.values() for q in row) for k in ("S","C","X")}
        (a.out/name/"units.json").write_text(json.dumps({"counts":tally,"cases":rows},indent=2)+"\n")
        print(name,tally)
