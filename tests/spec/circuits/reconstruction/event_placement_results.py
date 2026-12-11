"""Publish the measured cohort and small diagrams from the ordinary CLI replay."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
from shutil import copyfile
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from mapping_evidence import numbered_configuration, read, score, write


def proof_summary(folder, name):
    r = read(folder/name/"summary.json")
    assert r["report_sha256"] == sha256((folder/"report.json").read_bytes()).hexdigest()
    return dict(status=r["status"], obligations=len(r["obligations"]),
                results=Counter(v["status"] for v in r["obligations"]))


def collect(run, dest):
    clocked=any(c.get("event_bank") for c in read(run/"divider4"/"report.json")["allocation"]["configurations"])
    previous = read(Path("docs/research-questions/functional-mapping/reconstruction/whole/evaluation.json"))
    if clocked:
        previous=read(Path("docs/research-questions/functional-mapping/reconstruction/whole/event-placement/evaluation.json"))
    cases = {}
    units, scores = score(run, Path("tests/spec/cover/independent"))
    summary=read(run/"summary.json")
    assert len(summary)==44
    for key, rec in summary.items():
        path = run/key
        report = read(path/"report.json")
        boards = []
        for c in report["allocation"]["configurations"]:
            if not (numbered_configuration(c) or c.get("event_bank")):
                continue
            boards.append(dict(method=c.get("implementation"), parts=c["devices"], packages=c["chip_count"],
                               nets=len(c["package_nets"]), connected_pins=sum(map(len,c["package_nets"].values())),
                               unassigned=c["unassigned"], timing=c.get("package_paths",{}).get("status"),
                               regions=len(c.get("combinational_regions",[])), resources=c.get("fabric_metrics"),
                               dynamic_pad=c.get("dynamic_pad_enable"), trials=c.get("placement_search")))
        semantics=rec["initialized_graph_check"]
        proofs={}
        if (path/"partition/summary.json").exists():
            proofs["sampled_transfer"]=proof_summary(path,"partition")
            assert proofs["sampled_transfer"]["status"]=="PASS"
            assert read(path/"partition/summary.json")["publication"]=="PASS"
            proofs["sampled_transfer"]["publication_obligations"]=2
        if key=="filter":
            assert proofs["sampled_transfer"]["obligations"]==51
        if (path/"region-proof/summary.json").exists():
            proofs["numbered_pins"]=proof_summary(path,"region-proof")
            proofs["numbered_wiring_fault"]=proof_summary(path,"region-fault")
            proofs["boundary_wiring_fault"]=proof_summary(path,"region-boundary-fault")
            assert proofs["numbered_wiring_fault"]["status"]==proofs["boundary_wiring_fault"]["status"]=="COUNTEREXAMPLE"
            proofs["boundary_wiring_fault"]["connection"]=read(path/"region-boundary-fault/summary.json")["changed_connection"]
        pinned=list(path.glob("package-proof*.log"))
        assert all("SUCCESS" in f.read_text() for f in pinned)
        assert all("model found: FAIL" in f.read_text() for f in path.glob("package-mutant*.log"))
        clock_proof=path/"clocked-induction.log"
        if clock_proof.is_file():
            assert "SUCCESS" in clock_proof.read_text()
            proofs["clocked_pin_induction"]={"status":"PASS","scope":"Equal settled input samples from the specified activated seed; arbitrary future samples. Independent pin oracle against the original event relation."}
        if (path/"region-proof-factored/summary.json").is_file():
            proofs["factored_pins"]=proof_summary(path,"region-proof-factored")
            assert proofs["factored_pins"]["status"]=="PASS"
        checked=len(pinned)+int(proofs.get("numbered_pins",{}).get("status")=="PASS")+int("factored_pins" in proofs)+int("clocked_pin_induction" in proofs)
        assert checked==sum(c.get("logical_scope") is not None and bool(c.get("external_components"))
                            for c in report["allocation"]["configurations"]),key
        fsmd=report["architecture"].get("fsmd")
        event=None
        if fsmd:
            assert "no model found: SUCCESS" in (path/"event-transfer.log").read_text()
            source=report["functions"]["evidence"]["event_relation"]
            registers=fsmd["registers"]
            event=dict(classes=len(fsmd["classes"]), detectors=len(source["detectors"]),
                       source_transitions=fsmd["source_checks"]["source_transitions"], words=len(registers),
                       source_writes=len(source["updates"]), guarded_transfers=sum(len(s["writes"]) for s in registers.values()),
                       constant_control_candidates=[k for k,s in registers.items() if s["constant_control_candidate"]],
                       predicates=len(fsmd["predicates"]), decisions=len(fsmd["decisions"]), word_nodes=len(fsmd["words"]),
                       qualified_step="PASS", pad_interface=report["allocation"].get("event_pad_interface"))
        cases[key]=dict(source=rec["machine_sha256"], cli=rec["profile"], allocation_search_nodes=report["allocation"]["search_nodes"],
                        sampled_monolithic=semantics, proofs=proofs, numbered_boards=boards, checked_sampled_boards=checked-int("clocked_pin_induction" in proofs),
                        prior_numbered_boards=len(previous["cases"][key]["numbered_boards" if clocked else "boards"]), fsmd=event)
    fixed=[v for k,v in cases.items() if k.startswith("held-out/")]
    dest.mkdir(parents=True,exist_ok=True)
    write(dest/"evaluation.json",dict(baseline="86888b9a4b295a2d1ea6ba57fd1729eddd9ed076" if clocked else "5e64a8faa1c821c06bec5579fda86df4d11e6517",
          fixed_probe=scores, fixed_inputs_with_board=sum(bool(r["numbered_boards"]) for r in fixed),
          fixed_boards=sum(len(r["numbered_boards"]) for r in fixed),
          newly_complete=[k for k,r in cases.items() if r["numbered_boards"] and not r["prior_numbered_boards"]],
          sampled_numbered_proofs=sum(r["checked_sampled_boards"] for r in cases.values()), qualified_event_pin_proofs=sum("clocked_pin_induction" in r["proofs"] for r in cases.values()), cases=cases))
    for key in ("divider4","i2c","held-out/9","held-out/12","filter"):
        target=dest/key.replace("/","-")
        target.mkdir(exist_ok=True)
        copyfile(run/key/"architecture.svg",target/"architecture.svg")
        if key=="divider4":
            for name in ("report.json","report.html"):
                copyfile(run/key/name,target/name)
        if key=="i2c":
            r=read(run/key/"report.json")
            # Keep every field and every numbered pin; elide formatting whitespace.
            (target/"report.json").write_text(json.dumps(r,separators=(",",":"),ensure_ascii=False)+"\n")
            copyfile(run/key/"report.html",target/"report.html")

    return units,scores


def compare(run, baseline, dest, current):
    suite=Path("tests/spec/cover/independent")
    old,before=score(baseline,suite)
    new,after=current
    unit_rows=[]
    for i in sorted(old,key=int):
        for a,b in zip(old[i]["units"],new[i]["units"],strict=True):
            assert (a["name"],a["bits"],a["kind"])==(b["name"],b["bits"],b["kind"])
            keep=lambda u:{k:u[k] for k in ("direct","width_correct","assigned")}
            unit_rows.append(dict(case=i,name=b["name"],width=b["bits"],kind=b["kind"],before=keep(a),after=keep(b)))
    def pin_boards(report):
        def physical(c):
            wiring=[(row["unit"],row["part"],row["pins"]) for row in c["assignments"]]
            return sha256(json.dumps(wiring,sort_keys=True).encode()).hexdigest()
        return Counter(physical(c) for c in report["allocation"]["configurations"]
                       if c.get("external_components") and c.get("logical_scope"))
    cases={}
    for key in read(run/"summary.json"):
        a=read(baseline/key/"report.json")
        b=read(run/key/"report.json")
        assert a["machine_sha256"]==b["machine_sha256"]
        x,y=pin_boards(a),pin_boards(b)
        cases[key]=dict(before=x.total(),after=y.total(),retained=(x & y).total(),
                        missing_pin_fingerprints=list((x-y).elements()))
    write(dest/"comparison.json",dict(before=before,after=after,units=unit_rows,
        numbered_pin_identity=cases,scope="Same machine images and independent probes. A pin fingerprint covers component units, part numbers and numbered-pin wiring."))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("run",type=Path)
    p.add_argument("dest",type=Path)
    p.add_argument("--baseline-run",type=Path,help="Ordinary reports from the parent revision on the same cohort")
    args=p.parse_args()
    current=collect(args.run,args.dest)
    if args.baseline_run:
        compare(args.run,args.baseline_run,args.dest,current)
