"""Collect the measured stages without merging first attempts, bounded failures, or clock contracts."""
import argparse
import json
import re
import sys
from pathlib import Path
import model
import unseen
from boundaries import HERE
from assess import oracle, holdout
from collect import read, write, select

BASE = "3f929eba6184bf03b0869d8d7d3c603cf2b00845"
OLD = list(oracle.PINS) + list(holdout.PINS)

def slim(value):
    return select(value or {}, "status seconds peak_kib samples sample reason levels composition_status deadline period")
def physical(mapped):
    return select(read(mapped/"sampled_proof.json",{}),
        "status firmware_sha256 physical_verilog_sha256 stored_bits total_cells by_type area_um2 synthesis_seconds map_seconds mapped_proof_seconds mapped_induction")
def route(board):
    data=read(board/"route.json",{})
    if not data: return {}
    from collect import sha
    bit=board/"top.bit"
    return dict(utilization={k:v["used"] for k,v in data["utilization"].items() if k in
        ("TRELLIS_COMB","TRELLIS_FF","DP16KD","MULT18X18D","ALU54B")},
        fmax=data["fmax"],bit_sha256=sha(bit) if bit.exists() else None)
def classify_report(report):
    sel=report["semiconductor_selection"]
    req=sel["requirements"]
    configs=[dict(select(c,"status devices implementation conditions transfer assignments unassigned"))
        for c in report["allocation"]["configurations"] if c.get("transfer")]
    mcu={}
    for m in sel["microcontrollers"]:
        best=m.get("preferred")
        picked=m["attempts"][best] if isinstance(best,int) else {}
        mcu[m["part"]]=dict(select(m,"status gpio_capacity reason source"),selected=select(picked,
            "method input_register output_register direction_register gpio_banks_used budget pin_assignment reason conditions sample_ceiling_hz clock_hz cycles"))
    return dict(state=req.get("state"),physical_pads=req.get("known_gpio_count"),directional=req.get("directional_pads",[]),
        widths=report["functions"]["evidence"].get("word_transfer",{}).get("proved_width_reductions",[]),
        features=report["functions"]["features"],specialist_transfers=configs,
        partial=sel.get("specialist_ics"),mcu=mcu)
def collect_one(work,n,trial):
    old=n in OLD
    held=n in unseen.PINS
    group=(("old-base" if old else "base") if trial=="baseline" else "first" if trial=="first"
        else "old-final" if old else "hold-final" if held else "final")
    original=work/group/n
    tested=read(original/"result.json")
    if not tested:raise ValueError(f"Missing mandatory first run {original}")
    final=trial=="final"
    ship=next((p/n for p in (work/"release",work/"ship") if (p/n/"results.json").exists()),None) if final else None
    folder=ship or original
    rec=select(tested,"bytes sha256 seed trace samples")
    rec["run"]={k:slim(tested[k]) for k in ("spec","deploy","rtl_reference","fpga","asic","missing_evidence","cycle","induction","official") if k in tested}
    rec["selection"]=classify_report(read(folder/"spec/report.json"))
    rec["mapped"]=physical(folder/"asic")
    if trial != "first":
        size=read(work/("storage-final" if final else "storage-base")/n/"result.json")
        if size:rec["simplified_asic"]=size
    rec["board"]=route(folder/"portable/ulx3s-85") or route(folder/"led-board/ulx3s-85")
    if ship:
        ss=read(ship/"results.json")
        rec["regenerated"]={k:slim(v) for k,v in ss.items() if isinstance(v,dict) and "status" in v}
        rec["sample_core_sha256"]=ss.get("sample_core_sha256")
    if not rec["board"]:
        rec["board"]=route(work/("boards" if final else "baseline-boards")/n/"board")
    if trial=="baseline":
        proof=work/("base-proofs" if not old else "old-base-proofs")/n
    elif trial=="first": proof=work/"first-proofs"/n
    else: proof=work/("first-proofs" if held else "old-proofs" if old and "nonlinear" in n else
        "old-small-proofs" if old else "strict" if "rotate_filter" in n else "new-proofs")/n
    proof_data=read(proof/"proofs.json",{})
    rec["cold_attempt"]={k:slim(v) for k,v in proof_data.items() if isinstance(v,dict) and "status" in v}
    if trial=="baseline" and old:
        rec["prior_published"]="docs/comprehensive/results.json"
        prior=read(HERE.parents[1]/rec["prior_published"])[n]
        rec["prior_strict_attempts"]={k:slim(v) for k,v in prior["strict_attempts"].items()}
        rec["prior_xschem"]=select(prior.get("xschem") or {}, "status route emit compare")
        rec["prior_initialized"]=prior.get("warm")
    if final:
        rec["initialized"]=slim(read(work/"warm"/n/"timing/result.json")) or {"status":"NOT_TESTED"}
        rec["direct_composition"]=slim(read(work/"final-boundary"/n/"result.json") or read(work/"direct"/n/"result.json"))
        for label in ("aig-composition-verified","aig-composition"):
            result=read(work/label/n/"result.json")
            if result and (work/label/n/"proof/deadline.json").is_file():
                rec["aig_composition"]=result
                break
        deployed=read(work/"portable-qualified"/n/"report.json")
        if deployed:
            rec["timed_deploy"]=select(deployed,"status mode levels cells area_um2 commit_after_accept deadline physical_sha256 portable_rtl_sha256 program_sha256")
            rec["timed_board"]=route(work/"timed-board"/n)
            rec["timed_board_stages"]=read(work/"timed-board"/n/"measurements.json",{})
        pin=read(work/"latest-pins"/n/"check.json") or read(work/"pin-spec"/n/"settled.json")
        if pin:rec["independent_pins"]=pin
        sweep=read(work/"official-sweep"/n/"results.json")
        if sweep:rec["official_pair_batches"]=sweep
    shared_group=(("base-shared" if not old else "old-base-shared") if trial=="baseline" else "old-shared" if old else "shared")
    shared=read(work/shared_group/n/"results.json",{})
    if shared:
        rec["shared"]=dict(select(shared,"schedule finite partition fpga fmax_mhz resources cells asic"))
    if final:
        profile=read(work/"profile-final"/n/"result.json")
        if profile:rec["xschem_profile"]=profile
        alternate=physical(work/"sample-shared"/n/"asic")
        if alternate:rec["mapped_shared"]=alternate
        schematic=next((p for p in [work/"schematics"/folder.parent.name/n/"actual.json",
            work/"schematics"/group/n/"actual.json",work/"schematics/sample-shared"/n/"actual.json",work/"schematics"/shared_group/n/"actual.json",
            work/"xschem"/n/"actual.json"] if p.exists()),None)
        if schematic:
            net=read(schematic)
            matches=net.get("mapped_sha256")==rec["mapped"].get("physical_verilog_sha256")
            rec["xschem"]=dict(net,same_as_regenerated_combination=bool(matches),same_as_regenerated_shared=bool(alternate and net.get("mapped_sha256")==alternate.get("physical_verilog_sha256")),source=str(schematic.relative_to(work)))
        else: rec["xschem"]={"status":"NOT_TESTED"}
    return rec

def proofs(work):
    rows={}
    paths=[*sorted((work/"final-boundary").glob("*")), *sorted((work/"factored").glob("*")),
        *sorted((work/"aig-composition").glob("*")), *sorted((work/"aig-composition-verified").glob("*"))]
    for folder in paths:
        proof=folder/("composition/proof" if (folder/"audit.json").exists() else "proof")
        audit=read(folder/"audit.json",{})
        rec=dict(audit,completion=read(proof/"result.json",{}),deadline=read(proof/"deadline.json",{}))
        rec["obligations"]={}
        for f in sorted(proof.rglob("*.log")):
            text=f.read_text(errors="replace")
            sizes=re.findall(r"(\d+) variables and (\d+) clauses",text)
            if not sizes:continue
            outcome="PASS" if "SUCCESS" in text and "FAIL" not in text and "timeout" not in text.lower().split("solving sat problem")[-1] else "UNKNOWN"
            if "proof did fail" in text or "model found: FAIL" in text:outcome="FAIL"
            if "reached timeout" in text.lower() or "proof did time out!" in text:outcome="TIMEOUT"
            rec["obligations"][str(f.relative_to(proof))]=dict(status=outcome,largest_variables=max(int(a) for a,b in sizes),
                largest_clauses=max(int(b) for a,b in sizes),sat_queries=len(sizes))
            if f.parent.name=="reset-entry" and sizes:
                # This one Yosys invocation includes both the successful entry
                # condition and deliberate stronger arbitrary-reset probes.
                rec["obligations"][str(f.relative_to(proof))].update(
                    status="NOT_APPLICABLE",reason="Mixed startup probes; individual verdicts are in completion.startup.reset_to_pc_zero.")
        if folder.parent.name.startswith("aig-composition"):
            if not (proof/"deadline.json").exists(): continue
            previous=rows.get(folder.name, {})
            previous["aig"]=rec
            previous["aig"]["run"]=read(folder/"result.json",{})
            rows[folder.name]=previous
        else:
            rows[folder.name]=rec
        inner_timeouts=[key for key,stat in rec["obligations"].items() if stat["status"]=="TIMEOUT"]
        if inner_timeouts:
            rec["solver_timeouts"]=inner_timeouts
        for k in ("segment_28_cases.json","word_contract_cases.json","binding/result.json","portable_pins.json"):
            record=read(proof/k)
            if record:rec[k]=select(record,"status sampled_mask cases operator_steps cut_bits partitions")
        for label in ("before","after"):
            record=read(work/("equal-budget-"+label)/folder.name/"result.json")
            if record:rec["composition_180s_"+label]=record
        paired=read(work/"paired-600"/folder.name/"result.json")
        if paired:rec["baseline_composition_600s"]=paired
    return rows

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("work",type=Path);p.add_argument("out",type=Path)
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True)
    for trial,names,filename in [("baseline",OLD+list(model.PINS),"baseline.json"),
            ("first",list(unseen.PINS),"unseen-first.json"),("final",OLD+list(model.PINS)+list(unseen.PINS),"results.json")]:
        write(a.out/filename,{n:collect_one(a.work,n,trial) for n in names})
    write(a.out/"filter-proofs.json",proofs(a.work))
