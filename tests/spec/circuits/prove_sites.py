"""Verify the emitted fixed-gate wiring and programmed LUT contents.

Pin tables in this checker are independent of the production catalog. Return a
word graph using the physical output at each selected root, for the state and
pad miters in prove_architecture. All remaining operators are supplied by the
residual graph, not attributed to the selected part.
"""
from copy import deepcopy

SITES = {
    "SN74LVC1G386": {"XNOR": ([1,3],4)},
    "SN74LVC1G08": {"AND": ([1, 2], 4)},
    "AVR32DA28": {"CCL LUT0": ([22, 23, 24], 25), "CCL LUT1": ([2, 3, 4], 5)},
}


FIXED = {"SN74LVC1G08":8, "SN74LVC00A":7, "SN74LVC02A":1, "SN74LVC04A":1,
         "SN74LVC08A":8, "SN74LVC32A":14, "SN74LVC86A":6,"SN74LVC1G386":9}
for part, hc, fn in [
    ("SN74LVC00A", "SN74HC00N", "NAND"), ("SN74LVC02A", "SN74HC02N", "NOR"),
    ("SN74LVC04A", "SN74HC04N", "NOT"), ("SN74LVC08A", "SN74HC08N", "AND"),
    ("SN74LVC32A", "SN74HC32N", "OR"), ("SN74LVC86A", "SN74HC86N", "XOR"),
]:
    pins = [(1,2,3),(4,5,6),(9,10,8),(12,13,11)]
    if fn=="NOR":
        pins=[(2,3,1),(5,6,4),(8,9,10),(11,12,13)]
    if fn=="NOT":
        pins=[(1,2),(3,4),(5,6),(9,8),(11,10),(13,12)]
    FIXED[hc] = FIXED[part]
    SITES[hc] = SITES[part] = {f"{fn}{i+1}":(list(row[:-1]),row[-1]) for i,row in enumerate(pins)}


FIXED["CD74HC7266E"] = 9
SITES["CD74HC7266E"] = {
    "XNOR1": ([1, 2], 3), "XNOR2": ([5, 6], 4),
    "XNOR3": ([8, 9], 10), "XNOR4": ([12, 13], 11),
}


def lut_expression(names, table):
    if not names:
        return table & 1
    return ["select", names[-1], lut_expression(names[:-1], table >> (1 << (len(names)-1))),
            lut_expression(names[:-1], table)]


def physical_view(report, cfg):
    view = deepcopy(report["architecture"][cfg.get("connection_view","logic")])
    nodes, wires = view["nodes"], view["connections"]
    used, roots = set(), set()
    ((part, quantity),) = cfg["devices"].items()
    for assignment in cfg["assignments"]:
        package, site = assignment["package"], assignment["site"]
        assert 1 <= package <= quantity and (package, site) not in used
        used.add((package, site))
        pins, output = SITES[part][site]
        assert assignment["output_pin"] == output
        root = assignment["root"]
        assert root not in roots
        roots.add(root)
        by_pin = {p["pin"]: p["net"] for p in assignment["inputs"]}
        assert len(by_pin) == len(assignment["inputs"]) and list(by_pin) == pins[:len(by_pin)]
        numbered=assignment["pins"]
        assert numbered[str(output)]==f"n{root}"
        expected={str(pin):f"n{net}" for pin,net in [*by_pin.items(),(output,root)]}
        if part=="SN74LVC1G386": expected["6"]="3V3"
        assert numbered==expected
        table = assignment["TRUTH"] if part == "AVR32DA28" else FIXED[part]
        size = 1 << len(by_pin)
        for addr in range(1 << len(pins)):
            assert (table >> addr) & 1 == (assignment["matched_truth_table"] >> (addr % size)) & 1
        dst = f"n{root}"
        ports = [f"in{i}" for i in range(len(by_pin))]
        wires[:] = [e for e in wires if e["to"] != dst]
        for key, pin in zip(ports, pins):
            wires.append(dict(to=dst, input=key, output="value", role="data", width=1, **{"from":numbered[str(pin)]}))
        nodes[dst]["spec"].update(op="functional_cell", equation=lut_expression(ports, table))
    # Independent backwards walk from each actual register input. Split clear
    # and enable ports may require operations absent from a folded D cone.
    parents = {}
    for wire in wires:
        parents.setdefault(wire["to"], []).append(wire["from"])
    pending = [n for n in nodes if n.startswith("w") or n in ("pad_data", "pad_enable")]
    seen = set()
    while pending:
        n = pending.pop()
        if n not in seen:
            seen.add(n)
            pending.extend(parents.get(n, []))
    connected = {int(n[1:]) for n in seen if n.startswith("n")}
    assert roots <= connected
    assert connected - roots == set(cfg["residual_nets"])
    assert cfg["status"] == "PARTIAL MATCH" and cfg["unassigned"]
    return view


def verify(folder, yosys):
    import json
    from prove_architecture import prove
    r = json.loads((folder/"report.json").read_bytes())
    count = 0
    for cfg in r["allocation"]["configurations"]:
        if cfg.get("implementation") != "Functional cell pin mapping":
            continue
        view = physical_view(r, cfg)
        from shutil import copyfile
        work=folder/("site-proof-"+next(iter(cfg["devices"]))+"-"+cfg.get("connection_view","logic"))
        work.mkdir(exist_ok=True)
        copyfile(folder/"report.json",work/"report.json")
        if (folder/"sampled-circuits.sv").is_file():
            copyfile(folder/"sampled-circuits.sv",work/"sampled-circuits.sv")
        assert prove(work, yosys, override=view) == "PASS"
        duplicate = deepcopy(cfg)
        duplicate["assignments"].append(duplicate["assignments"][0])
        try:
            physical_view(r, duplicate)
        except AssertionError:
            pass
        else:
            raise AssertionError("duplicate resource accepted")
        count += 1
    return count


if __name__ == "__main__":
    from argparse import ArgumentParser
    from pathlib import Path
    p = ArgumentParser(description=__doc__)
    p.add_argument("yosys",type=Path)
    p.add_argument("folders",nargs="+",type=Path)
    args=p.parse_args()
    for f in args.folders:
        print(f, verify(f, args.yosys.resolve()), flush=True)
