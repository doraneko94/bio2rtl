"""Summarize measured reports. No recognition decisions read this file."""
import argparse
import collections
import hashlib
import json
import statistics
from pathlib import Path


def digest(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def read(path): return json.loads(path.read_text())


def cohort(root, name):
    base=root/name
    samples=read(base/"observations.json")
    units=read(base/"units.json")
    emu=read((base/"emulation" if name=="independent" else root/"check-mixed")/"exercise.json")
    official=read(base/"official-results.json")["status_by_image"]
    rows=[]
    for sample in samples:
        i=str(sample["id"]);f=base/i/"analysis"
        r=read(f/"report.json")
        prev=read((base/i/"baseline" if name=="development" else root/"independent-baseline"/i/"analysis")/"report.json")
        g=r["functions"]; c=g.get("circuits",{})
        priced=[]
        for cfg in read(base/i/"cpu/report.json")["allocation"]["configurations"] if (base/i/"cpu/report.json").exists() else []:
            if not cfg.get("pico_sdk_startup_c") or not cfg['devices'].keys() <= {"RP2040","RP2350A"}: continue
            t=cfg["timing"]; m=t.get("compiled_update",t.get("compiled_residual",{}))
            priced.append({"device":cfg["devices"],"method":cfg["implementation"],"mode":cfg.get("partition_mode"),"status":cfg["status"],"prices":[[q["purchase_quantity_per_part"],q["chips_per_assembly_micros"],q["currency"]] for q in cfg["price"]],
                "work":cfg.get("work"),"assignments":cfg["assignments"],"static_instructions":m.get("static_disassembled_instructions"),"slots":m.get("cfg_instruction_slots"),
                "zero_wait":m.get("zero_wait_update_cycles"),"wcet":m.get("wcet_cycles"),"pio_words":cfg.get("used_words"),"firmware":cfg["pico_sdk_startup_c"]})
        physical=None
        if (f/"ecp5-core/route.json").exists():
            route=read(f/"ecp5-core/route.json")
            physical={"flow":"out of context, 25 MHz objective","part":"LFE5U-85F-6BG381C",
                "combinational_sites":route["utilization"]["TRELLIS_COMB"]["used"],"ff":route["utilization"]["TRELLIS_FF"]["used"],"post_route_clocks_MHz":route["fmax"]}
        rows.append({"id":int(i),"purpose":sample["purpose"],"bytes":sample["bytes"],"cores":1,"machine_sha256":r["machine_sha256"],
            "previous_high_level":[x["kind"] for x in prev["functions"]["features"].values()],"current_high_level":sample["features"],
            "units":units["cases"][i],"operator_counts":dict(collections.Counter(n["kind"] for n in c.get("nets",{}).values() if n["kind"]!="wire")),
            "internal_registers":[s for s in c.get("storage",[]) if s["role"]=="internal"],"edges":c.get("sample_edges",{}),"inverted_edges":c.get("negated_sample_edges",{}),
            "unclassified":g["residual"],"time_seconds":sample["seconds"],"peak_rss_KiB":sample["peak_rss_KiB"],"next_state_cut_sat":(f/"cut-proof.log").is_file() and "SUCCESS" in (f/"cut-proof.log").read_text(),
            "all_retained_net_sat":(f/"net-proof.log").is_file() and "SUCCESS" in (f/"net-proof.log").read_text(),"whole_cpu_native_samples":sample["native_sample_checks"],
            "offload_native_samples":emu[i],"official":official[i],"implementations":priced,"fabric":physical,"physical":"NOT_TESTED"})
    # Count implemented model coverage of a mode once per application, even
    # where two parts share that template or the report contains several covers.
    return {"unit_counts":units["counts"],"programs":len(rows),"official_pad_pass":sum(v["official"]["status"]=="PASS" for v in rows),
        "reconstructed":sum(v["next_state_cut_sat"] for v in rows),"all_cpu":sum(bool(v["whole_cpu_native_samples"]) for v in rows),
        "cpu_with_offload":sum(any(m["method"]=="Sampled circuit partition" for m in v["offload_native_samples"]) for v in rows),
        "autonomous_pio":sum(any(m["method"]=="PWM strobe and parallel capture register" for m in v["offload_native_samples"]) for v in rows),
        "cpu_free_hardwired_chip":0,"verified_physical_speed":0,"precision_scope":"Digital values on demanded bits, serialized cut and initialized transition. Source-purpose interpretation audited separately.",
        "correct_arithmetic_logic_mux_shift_compare":sum(sum(v["operator_counts"].values()) for v in rows if v["all_retained_net_sat"]),
        "emitted_arithmetic_logic_mux_shift_compare":sum(sum(v["operator_counts"].values()) for v in rows),
        "entire_expected_unit_set":sum(all(u["attribution"]=="S" for u in v["units"]) for v in rows),"rows":rows}


def scale(root):
    result={}
    lines=[v.split() for v in (root/"large-interleaved.tsv").read_text().splitlines()]
    for name,tag in [("before","baseline"),("after","frozen-cli")]:
        r=read(root/"interleaved"/tag/"report.json");g=r["functions"];c=g.get("circuits",{});ev=g["evidence"]
        result[name]={"warm_runs":[[float(t),int(rss)] for k,t,rss in lines if k==tag],
            "median_seconds":statistics.median(float(t) for k,t,rss in lines if k==tag),"median_peak_rss_KiB":statistics.median(int(rss) for k,t,rss in lines if k==tag),
            "word_nodes":len(ev["word_transfer"]["nodes"]),"cut_nets":len(c.get("nets",{})),"classes":dict(collections.Counter(n["kind"] for n in c.get("nets",{}).values())),
            "state":c.get("storage",[]),"residual":g["residual"],"source_bytes":4076}
    return result

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("root",type=Path);p.add_argument("destination",type=Path)
    p.add_argument("--evidence", type=Path, help="Verified archive produced by evidence.py for these runs")
    a=p.parse_args()
    data={"baseline":"49e563d5a0127c08defabe9fe085bd3ac060ae46","freeze":read(Path(__file__).parent/"independent/manifest.json")["recognizer"],
          "expectations_commit":"2b71524","binary_sha256":digest(a.root/"frozen-cli"),"cohorts":{n:cohort(a.root,n) for n in ("development","independent")},"large":scale(a.root)}
    if a.evidence:
        checked = read(a.root / "verified.json")
        data["regression"] = checked["regressions"]
        data["large"]["exhaustive_comparison"] = checked["full_support"]
        data["linked_firmware"] = checked["firmware"]
        data["artifacts"] = {"reports_and_proofs": {"file": a.evidence.name, "sha256": digest(a.evidence),
                            "matching_html_json_pairs": checked["report_pairs"]},
                            "bench_images": {"file": "pico-firmware.zip", "sha256": checked["firmware_zip_sha256"]}}
    (a.destination).write_text(json.dumps(data,indent=2)+"\n")
