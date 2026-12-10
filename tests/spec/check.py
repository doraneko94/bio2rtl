"""Independent checks of GNU-linked BIO variants and Pico SDK pioasm opcodes."""
import hashlib, html, json, pathlib

def report(n):
    return json.loads(pathlib.Path(n, "report.json").read_text())

def nodes(n):
    return list(report(n)["functions"]["features"].values())

def setups(n):
    return report(n)["allocation"]["configurations"]

def find(n, part):
    return next(s for s in setups(n) if part in s["devices"])

def counts(n):
    return [(f["width"], f["edge"]) for f in nodes(n) if f["kind"] == "counter"]

for name, edges in [("parallel", ["falling"]*2), ("alternate", ["falling"]*2),
                    ("rising", ["rising"]*2), ("mixed", ["falling","rising"]),
                    ("three", ["falling"]*3), ("packed", ["falling"]*2)]:
    assert sorted(counts(name)) == sorted((4,e) for e in edges), (name,counts(name))
    assert not report(name)["functions"]["residual"]
    s = find(name,"RP2040")
    assert s["status"] == "CONDITIONAL MATCH" and len(s["assignments"]) == len(edges)+1
    assert s["block_words_used"] == 3+12*len(set(edges))
    assert any(c["devices"].get("SN74LV393A")==((len(edges)+1)//2)
               and c["status"]=="CONDITIONAL MATCH" for c in setups(name))
    # A sampled rising edge can use the complementary output of the capture FF.
    for c in setups(name):
        for a in c["assignments"]:
            if a.get("unit","").startswith("SN74LV393A#"):
                f=report(name)["functions"]["features"][a["function"]]
                assert a["CLK"].endswith(".Q_n" if f["edge"]=="rising" else ".Q")
    print(name, counts(name), s["block_words_used"], "PIO instruction words")
assert any(f["kind"]=="shift_register" and f["width"]==4 for f in nodes("shifter"))
for n in [32,64]:
    assert any(f["width"]==n and f["outputs"]=={"8":n-1} for f in nodes("word"+str(n))), nodes("word"+str(n))
assert report("unclassified")["functions"]["residual"]
assert all("MATCH" not in s["status"] or s["status"]=="PARTIAL MATCH" for s in setups("unclassified"))

# Model only opcodes actually assembled for the sampled templates. Unknown
# instructions fail. Executes each possible 4-bit state, old/new input and phase.
def step(words, pc, x, level, output, wrap, target):
    word=words[pc]; op=word>>13; a=(word>>5)&7; b=word&31
    nxt=target if pc==wrap else pc+1
    if op==0:
        if a==0 or (a==2 and x!=0) or (a==6 and level):
            nxt=b
        assert a in (0,2,6)
        if a==2: x=(x-1)&0xffffffff
    elif op==5:
        if a==0 and b==9: output=(~x)&0xffffffff
        else: assert a==2 and b==2, hex(word) # nop is mov y,y
    elif op==7 and a==0: output=b
    else: raise AssertionError(hex(word))
    return nxt,x,output,1+((word>>8)&31)

def clock_frame(p,pc,x,level,out):
    elapsed=0
    while elapsed<5:
        pc,x,out,dt=step(p[0],pc,x,level,out,*p[1:])
        elapsed+=dt
    assert elapsed==5
    return pc,x,out

tested=0
for name in ["parallel","rising","mixed"]:
    for a in find(name,"RP2040")["assignments"]:
        filename="pio-"+hashlib.sha256(a["program"].encode()).hexdigest()+".pio.json"
        compiled=json.loads(pathlib.Path(name,filename).read_text())["programs"][0]
        words=[int(w["hex"],16) for w in compiled["instructions"]]
        assert len(words)==a["words"]
        p=words, compiled["wrap"], compiled["wrapTarget"]
        f=report(name)["functions"]["features"][a["function"]]
        if f["kind"]=="periodic":
            pc=0; elapsed=0; out=0; changes=[]
            while elapsed<80:
                old=out;pc,_,out,dt=step(words,pc,0,0,out,*p[1:])
                if old!=out: changes.append(elapsed)
                elapsed+=dt
            assert changes==list(range(6,80,5))
            continue
        pc_high,_,_=clock_frame(p,0,0xffffffff,1,0)
        for old in [0,1]:
            for level in [0,1]:
                for count in range(16):
                    pc,x,out=clock_frame(p,pc_high if old else 0,(~count)&0xffffffff,level,count)
                    want=(count+int((old,level)==((0,1) if f["edge"]=="rising" else (1,0))))%16
                    assert (out&15,(~x)&15,pc)==(count,want,pc_high if level else 0)
                    tested+=1
print(tested,"counter frame checks on pioasm words passed")

for n in ["shared_pwm", "different_pwm"]:
    fs = nodes(n)
    assert len(fs)==2 and all(f["kind"]=="pwm" for f in fs)
    assert [f["evidence"]["period_ticks"] for f in fs] == ([16,16] if n=="shared_pwm" else [16,8])
    timer=find(n,"STM32G031K8")
    assert len(timer["assignments"]) == (2 if n=="shared_pwm" else 1)
    assert timer["status"]=="PARTIAL MATCH"
    s=find(n,"RP2040")
    assert s["status"]=="CONDITIONAL MATCH" and len(s["assignments"])==2
    for a in s["assignments"]:
        f=report(n)["functions"]["features"][a["function"]]
        wave=f["evidence"]["sampled_output_after_each_tick"]
        filename="pio-"+hashlib.sha256(a["program"].encode()).hexdigest()+".pio.json"
        compiled=json.loads(pathlib.Path(n,filename).read_text())["programs"][0]
        words=[int(w["hex"],16) for w in compiled["instructions"]]
        pc=out=elapsed=0
        while elapsed<5*len(wave)*3:
            pc,_,out,dt=step(words,pc,0,0,out,compiled["wrap"],compiled["wrapTarget"])
            for cycle in range(elapsed,elapsed+dt):
                assert out == (int(f["initial"]) if cycle<6 else wave[((cycle-6)//5)%len(wave)])
            elapsed+=dt
assert report("phantom")["functions"]["residual"]
for path in pathlib.Path(".").glob("*/report.json"):
    serialized=path.read_text()
    assert html.escape(serialized,quote=False).replace('"','&quot;') in path.with_name("report.html").read_text()
print("PWM phases, shared timer conflicts and embedded JSON checked")
window=report("window")["functions"]
assert sorted(f["kind"] for f in window["features"].values())==["counter","data_hold","timer"]
assert any(e["role"]=="capture sum before clear" for e in window["connections"])
assert not window["residual"] and not any(s["status"]=="CONDITIONAL MATCH" for s in setups("window") if s.get("implementation") != "PWM sample strobe and full-speed PIO")
for a in find("shifter","RP2040")["assignments"]:
    f=report("shifter")["functions"]["features"][a["function"]]
    if f["kind"]!="shift_register": continue
    filename="pio-"+hashlib.sha256(a["program"].encode()).hexdigest()+".pio.json"
    compiled=json.loads(pathlib.Path("shifter",filename).read_text())["programs"][0]
    words=[int(w["hex"],16) for w in compiled["instructions"]]
    assert compiled["wrapTarget"]==0 and compiled["wrap"]==len(words)-1
    for old in range(16):
        for level in (0,1):
            isr=y=old
            elapsed=0
            for word in words:
                op,a,b=word>>13,(word>>5)&7,word&31
                if (op,a,b)==(2,0,1): isr=(isr<<1)|level
                elif (op,a,b)==(5,0,2):
                    assert elapsed==1 and (y&15)==old
                elif (op,a,b)==(5,2,6): y=isr
                else: raise AssertionError(hex(word))
                elapsed+=1+((word>>8)&31)
            assert elapsed==5 and y&15==((old<<1)|level)&15
print("32 shift frames on assembled PIO words passed")

# Place the actual assembler output in a shared 32-word block, applying the
# SDK's JMP origin relocation. Start three independent SMs on the same clock.
def integrated():
    conf=find("parallel","RP2040")
    memory={}
    machines=[]
    driven=set()
    for a in conf["assignments"]:
        path="pio-"+hashlib.sha256(a["program"].encode()).hexdigest()+".pio.json"
        p=json.loads(pathlib.Path("parallel",path).read_text())["programs"][0]
        offset=a["program_offset"]
        for i,ins in enumerate(p["instructions"]):
            w=int(ins["hex"],16)
            if w>>13==0: w=(w&~31)|((w&31)+offset)
            assert memory.setdefault(i+offset,w)==w and i+offset<32
        pads=set(a["outputs_bio_to_gpio"].values())
        assert not pads & driven
        driven |= pads
        machines.append(dict(a=a,pc=offset,x=a["initialize_X_to"],y=0,awake=0,
                             wrap=p["wrap"]+offset,target=p["wrapTarget"]+offset))
    assert len(memory)==conf["block_words_used"] and len(driven)==9
    old=a_count=b_count=phase=staged=published=0
    for t in range(512*5):
        tick=t//5
        level=(tick//3%2)|((tick//7%2)<<1)
        if t%5==0:
            next_out=staged
            falling=old&~level; old=level
            a_count=(a_count+bool(falling&1))%16
            b_count=(b_count+bool(falling&2))%16
            phase^=1; staged=(phase<<16)|(a_count<<8)|(b_count<<12)
        if t%5==1: published=next_out
        got=0
        levels={}
        for m in machines:
            a=m["a"]
            f=report_cache[a["function"]]
            if a["input_gpio"] is not None:
                levels[a["input_gpio"]]=(level>>f["input"])&1
            if t==m["awake"]:
                m["pc"],m["x"],m["y"],dt=step(memory,m["pc"],m["x"],levels.get(a["input_gpio"],0),m["y"],m["wrap"],m["target"])
                m["awake"]+=dt
            for bio,rp in a["outputs_bio_to_gpio"].items():
                got|=((m["y"]>>(rp-a["out_and_set_base"]))&1)<<int(bio)
        assert got==published,(t,got,published)
    assert set(levels).isdisjoint(driven)
report_cache=report("parallel")["functions"]["features"]
integrated()
print("512 integrated sample frames of the three relocated PIO state machines passed")
assert any(s["devices"].get("SN74LV595A")==1 and s["status"]=="CONDITIONAL MATCH" for s in setups("shifter"))
