"""Check the numbered package netlist against the full sampled word recurrence.

The pin oracle is independent of the catalog. POR and oscillator are ideal
sources. A reset sample precedes comparisons; pad delay and oscillator accuracy
are outside this proof. Save the counterexample for a swapped feedback wire.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess

def compare_digit(name, net, bus, drive):
    assert (name(8),name(16)) == ("GND","3V3")
    a,b=bus([10,12,13,15]),bus([9,11,14,1])
    for op,ci,co in (("<",2,7),("==",3,6),(">",4,5)):
        drive(name(co),f"({a} == {b}) ? {net(ci)} : ({a} {op} {b})")


def miter(packages, mutate, state_width, publication_fault=False, aliases=None, event_bank=None, restoration=None, physical_ports=False):
    top = ["module m(input clk, rst, input [31:0] x, output ok);",
           f"wire [{state_width-1}:0] ref_state; wire [31:0] expected,oe; bio_sampled ref0(clk,rst,1'b1,x,expected,oe,ref_state);",
           "reg initialized=0; always @(posedge clk) if (rst) initialized <= 1; reg active; always @(posedge clk) active <= !rst;"]
    driven = set()
    checks = []
    changed = False
    def get(name):
        if name == "3V3": return "1'b1"
        if name == "GND": return "1'b0"
        if name == "sample": return "clk"
        if name == "reset_n": return "!rst"
        if name.startswith("GPIO"): return f"x[{int(name[4:])}]"
        assert re.fullmatch(r"[a-z][a-z0-9]*", name), name
        return "n_" + name
    def drive(name, expr, clock=False):
        if name == "NC": return
        assert name not in driven
        driven.add(name)
        dest = "n_" + name
        top.append(f"reg {dest}; always @(posedge clk) {dest} <= {expr};" if clock
                   else f"wire {dest} = {expr};")
    for unit in packages:
        part, pins = unit["part"], unit["pins"]
        name = lambda i: pins[str(i)]
        net = lambda i: get(name(i))
        def bus(pins):
            return "{"+",".join(net(i) for i in reversed(pins))+"}"
        if part == "CD74HC85":
            compare_digit(name, net, bus, drive)
        elif part == "CD74HC194":
            assert (name(1),name(8),name(11),name(16))==("reset_n","GND","sample","3V3")
            q=f"shift{len(top)}"
            parallel=bus([3,4,5,6])
            top.append(f"reg [3:0] {q}; always @(posedge clk) if (rst) {q}<=0; else case ({{{net(10)},{net(9)}}}) 1: {q}<={{{q}[2:0],{net(2)}}}; 2: {q}<={{{net(7)},{q}[3:1]}}; 3: {q}<={parallel}; endcase")
            for i,pin in enumerate([15,14,13,12]):
                drive(name(pin),f"{q}[{i}]")
        elif part == "SN74HC163":
            assert (name(2),name(8),name(16)) == ("sample","GND","3V3")
            q=f"counter{len(top)}"
            load=bus([3,4,5,6])
            top.append(f"reg [3:0] {q}; always @(posedge clk) if (!({net(1)})) {q} <= 0; else if (!({net(9)})) {q} <= {load}; else if ({net(7)} && {net(10)}) {q} <= {q}+1'b1;")
            for i,pin in enumerate([14,13,12,11]):
                drive(name(pin),f"{q}[{i}]")
            drive(name(15),f"(&{q}) & {net(10)}")
        elif part == "SN74LVC139A":
            assert (name(8),name(16))==("GND","3V3")
            for e,a,b,ys in ((1,2,3,[4,5,6,7]),(15,14,13,[12,11,10,9])):
                for code,y in enumerate(ys):
                    drive(name(y),f"({net(e)} || ({{{net(b)},{net(a)}}} != 2'd{code}))")
        elif part == "SN74LVC1G386":
            assert (name(2),name(5))==("GND","3V3")
            drive(name(4),f"({net(1)} ^ {net(3)} ^ {net(6)})")
        elif part in ("SN74LVC00A","SN74LVC02A","SN74LVC04A","SN74LVC08A","SN74LVC32A","SN74LVC86A"):
            assert (name(7),name(14)) == ("GND","3V3")
            if part == "SN74LVC04A":
                for a,y in [(1,2),(3,4),(5,6),(9,8),(11,10),(13,12)]:
                    drive(name(y),f"~{net(a)}")
            else:
                op = {"SN74LVC00A":"&","SN74LVC02A":"|","SN74LVC08A":"&","SN74LVC32A":"|","SN74LVC86A":"^"}[part]
                inv = "~" if part in ("SN74LVC00A","SN74LVC02A") else ""
                layout = [(2,3,1),(5,6,4),(8,9,10),(11,12,13)] if part=="SN74LVC02A" else [(1,2,3),(4,5,6),(9,10,8),(12,13,11)]
                for a,b,y in layout:
                    drive(name(y),f"{inv}({net(a)} {op} {net(b)})")
        elif part == "CD74HC283":
            assert (name(8),name(16)) == ("GND","3V3")
            a,b=bus([5,3,14,12]),bus([6,2,15,11])
            cin=net(7)
            if mutate and not publication_fault and not changed:
                cin=f"(~{cin})"
                changed=True
            total=f"digit{len(top)}"
            top.append(f"wire [4:0] {total} = {a} + {b} + {cin};")
            for i,pin in enumerate([4,1,13,10,9]):
                drive(name(pin),f"{total}[{i}]")
        elif part == "SN74LV157A":
            assert name(8) == "GND" and name(16) == "3V3"
            for a,b,y in [(2,3,4),(5,6,7),(11,10,9),(14,13,12)]:
                if mutate and not publication_fault and not changed and name(y) != "NC" and name(a)!=name(b):
                    a,b = b,a
                    changed = True
                drive(name(y), f"~{net(15)} & ({net(1)} ? {net(b)} : {net(a)})")
        elif part == "SN74LV273A":
            assert [name(i) for i in (1,10,11,20)] == ["reset_n","GND","sample","3V3"]
            for d,q in [(3,2),(4,5),(7,6),(8,9),(13,12),(14,15),(17,16),(18,19)]:
                drive(name(q), f"rst ? 1'b0 : {net(d)}", True)
        elif part == "SN74LVC574A":
            assert [name(i) for i in (10,11,20)] == ["GND","sample","3V3"]
            for i in range(8):
                dest = name(19-i)
                if dest == "NC": continue
                bit = int(dest.removeprefix("GPIO"))
                data=net(2+i)
                if mutate and publication_fault and not changed:
                    data=f"~({data})"
                    changed=True
                drive(dest, data, True)
                checks.append((bit, f"~{net(1)}"))
        elif part in ("SN74LVC1G125","SN74LVC1G07"):
            assert (name(3),name(5))==("GND","3V3")
            bit=int(name(4).removeprefix("GPIO"))
            active=f"~({net(1)})" if part=="SN74LVC1G125" else f"~({net(2)})"
            value=net(2) if part=="SN74LVC1G125" else "1'b0"
            if mutate and publication_fault and not changed:
                active=f"~({active})"
                changed=True
            drive(name(4),value)
            checks.append((bit,active))
        elif part == "SN74LVC1G74":
            assert [name(i) for i in (1,2,4,5,6,7,8)] == ["sample","3V3","GND","NC","reset_n","3V3","3V3"]
            drive(name(3), "rst", True)
        elif part == "LTC6900":
            assert [name(i) for i in (1,2,3,5)] == ["3V3","GND","rset","sample"]
        elif part == "MCP100T-300I/TT":
            assert [name(i) for i in (1,2,3)] == ["reset_n","3V3","GND"]
        else:
            raise ValueError(part)
    assert checks and (not mutate or changed)
    if physical_ports:
        top[:3]=["module pin_board(input clk,rst,input [31:0] x,output [31:0] data,oe);"]
        ports=dict(checks)
        for b in range(32):
            enable=ports.get(b,"1'b0")
            value=f"n_GPIO{b}" if b in ports else "1'b0"
            top.append(f"assign oe[{b}]={enable}; assign data[{b}]={value};")
        return "\n".join(top+["endmodule"])
    mask = sum(1 << b for b, _ in checks)
    terms = [f"(!active || (oe & ~32'h{mask:08x}) == 0)"]
    if not any(u["part"] in ("SN74LVC1G125","SN74LVC1G07") for u in packages):
        terms.append(f"(!active || oe == 32'h{mask:08x})")
    # Strengthen induction with the state relation. Both base and step prove
    # this relation, including reset and arbitrary future pin combinations.
    for signal in sorted(driven):
        lane = re.fullmatch(r"state(\d+)b(\d+)",signal)
        if lane:
            bit = 32*int(lane[1])+int(lane[2])
            flip=int(restoration is not None and int(lane[1])==restoration["kept"] and bool(restoration["kept_reset_xor"]>>int(lane[2])&1))
            terms.append(f"(n_{signal} == (ref_state[{bit}] ^ 1'b{flip}))")
    if restoration:
        kept,removed=restoration["kept"],restoration["removed"]
        pins=[];mask=restoration["variable_mask"]
        for b in reversed(range(mask.bit_length())):
            key=f"state{kept}b{b}"
            physical=(aliases or {}).get(key,key)
            assert physical in driven
            pins.append(get(physical))
        restored="({"+",".join(pins)+"} ^ 32'd"+str(restoration["kept_reset_xor"])+")"
        terms.append(f"((({restored} + 32'd{restoration['offset']}) ^ ref_state[{32*removed}+:32]) & 32'd{mask}) == 0")
    for alias,owner in (aliases or {}).items():
        lane=re.fullmatch(r"state(\d+)b(\d+)",alias)
        assert lane and alias not in driven and owner in driven
        bit=32*int(lane[1])+int(lane[2])
        terms.append(f"({get(owner)} == ref_state[{bit}])")
    if event_bank:
        for row in event_bank:
            for b in range(32):
                q=f"state{row['word']}b{b}"
                k=32*row['word']+b
                if row['variable_mask'] >> b & 1:
                    assert q in driven or q in (aliases or {}), q
                else:
                    terms.append(f"(ref_state[{k}] == 0)")
        terms[0]=f"(oe & ~32'h{mask:08x}) == 0"
    for bit, enable in checks:
        visible=f"oe[{bit}]" if event_bank else f"(active && oe[{bit}])"
        terms.append(f"(({enable}) == {visible} && (!({enable}) || n_GPIO{bit} == expected[{bit}]))")
    top.append("assign ok = !initialized || (" + " && ".join(terms) + "); endmodule")
    return "\n".join(top)+"\n"

def main():
    p = argparse.ArgumentParser()
    p.add_argument("yosys", type=Path)
    p.add_argument("reports", type=Path, nargs="+")
    a = p.parse_args()
    for case in a.reports:
        cfgs = json.loads((case/"report.json").read_text())["allocation"]["configurations"]
        options = [c for c in cfgs if c.get("external_components") and c.get("logical_scope") and not c.get("event_bank")]
        assert options
        refpath=case/"sampled-circuits.sv"
        reference=(refpath.read_text() if refpath.exists() else
                   json.loads((case/"report.json").read_bytes())["implementation_models"]["files"]["sampled-circuits.sv"])
        width=int(re.search(r"reg \[(\d+):0\] state;",reference)[1])+1
        declaration="pad_data, pad_oe);"
        assert reference.count(declaration)==1
        reference=reference.replace(declaration,f"pad_data, pad_oe, output [{width-1}:0] ref_state);")
        reference=reference.replace("bio_cut_step evaluate", "assign ref_state=state;\nbio_cut_step evaluate")
        (case/"package-reference.sv").write_text(reference)
        # Every numbered pin on the drawn board must be on its model's net.
        for c in options:
            expected = {}
            for unit in c["assignments"]:
                for pin,net in unit["pins"].items():
                    if net!="NC":
                        expected.setdefault(net, set()).add(f"{unit['unit']}.{pin}")
            assert expected == {net:set(pins) for net,pins in c["package_nets"].items()}
            if c.get("timing_variant"):
                original = next(o for o in options if o["implementation"] == c["implementation"] and not o.get("timing_variant"))
                assert original["package_paths"]["max_capture_minus_launch_skew_ps_for_hold"] < 0
                assert c["package_paths"]["max_capture_minus_launch_skew_ps_for_hold"] >= 0
                assert c["package_paths"]["maximum_estimated_sampling_hz"] > 0
                assert c["devices"] != original["devices"]
            for mutant in [False,True]:
                stem = ("package-mutant" if mutant else "package-proof")+("-dag" if c["implementation"]=="Observable logic in shared-select packages" else "")
                if c.get("integrated_state_cells") is not None: stem += "-integrated"
                if c["implementation"].startswith("Synchronous counter"): stem += "-counter"
                if c.get("timing_variant"): stem += "-buffered"
                if c.get("quality_alternative"): stem += "-factored"
                if c.get("state_restoration"): stem += "-restored"
                if c["implementation"].startswith("Shift register with"): stem += "-shift"
                (case/f"{stem}.sv").write_text(miter(c["assignments"], mutant,width,
                    publication_fault="integrated_state_cells" in c, aliases=c.get("shared_registers"),restoration=c.get("state_restoration")))
                run = (f"-seq 10 -falsify -dump_vcd {stem}.vcd" if mutant else
                       "-seq 4 -tempinduct -maxsteps 12 -verify")
                script = f"read_verilog -sv package-reference.sv {stem}.sv; prep -top m -flatten; check -assert; sat {run} -set-at 1 rst 1 -prove ok 1 -show x"
                output = subprocess.run([a.yosys.resolve(), "-p",script],cwd=case, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
                (case/f"{stem}.log").write_bytes(output.stdout)
                assert output.returncode == 0 and (b"FAIL" if mutant else b"SUCCESS") in output.stdout, output.stdout[-2000:]
        # Reverse the external reset polarity at the numbered storage packages.
        netlist=miter(options[0]["assignments"], False, width,aliases=options[0].get("shared_registers"),restoration=options[0].get("state_restoration"))
        assert "rst ? 1'b0 :" in netlist
        (case/"reset-mutant.sv").write_text(netlist.replace("rst ? 1'b0 :", "!rst ? 1'b0 :"))
        script=("read_verilog -sv package-reference.sv reset-mutant.sv; prep -top m -flatten; "
                "sat -seq 10 -falsify -set-at 1 rst 1 -prove ok 1 -show x -dump_vcd reset-mutant.vcd")
        with (case/"reset-mutant.log").open("w") as log:
            subprocess.run([a.yosys.resolve(),"-p",script],cwd=case,stdout=log,stderr=subprocess.STDOUT,check=True)
        assert (case/"reset-mutant.vcd").is_file()
        # Two instances claiming the same output driver must be rejected.
        units = options[0]["assignments"]
        duplicate=next(u for u in units if u["part"]=="SN74LV273A")
        try:
            miter([*units,duplicate],False,width)
        except AssertionError:
            pass
        else:
            raise AssertionError("duplicated storage resource accepted")
        print(case, "induction PASS, feedback mutation detected")
if __name__ == "__main__":
    main()
