"""Collect the nine selection runs, keeping model estimates separate from quotations and tests."""
import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

p=argparse.ArgumentParser(description=__doc__)
p.add_argument("run",type=Path)
p.add_argument("output",type=Path)
a=p.parse_args()
names=("meter","pwm","hold6","parallel","serial","hold","pulse","tally","vote")
rows={}
counts=Counter()
priced_sets=set()
known=set()
for name in names:
    folder=a.run/name
    report=json.loads((folder/"report.json").read_bytes())
    choices=report["allocation"]["prototype_choices"]
    record=dict(machine_sha256=report["machine_sha256"],clock=report["clock"],models=[])
    rows[name]=record
    counts["implementation_rows"] += len(choices)
    for r in choices:
        devices=r["devices"]
        t=r["package_paths"] or {}
        price=r["prices"]["production_bom"] or {}
        if price:
            assert price["purchase_quantity_per_part"]==100
            assert price["component_subtotal_micros"]==sum(l["subtotal_micros"] for l in price["lines"])
            if price.get("comparable_basket"):
                priced_sets.add((str(sorted(devices.items())),price["component_subtotal_micros"]))
                counts["same_quantity_bom_rows"]+=1
        rate=r["modeled_sample_ceiling_hz"]
        if rate is not None:
            assert rate>0 and r["performance"]["evidence"] in ("IMPLEMENTATION_MODEL","CONDITIONAL_ESTIMATE","LINKED_CONDITIONAL_ESTIMATE","OPERATION_ESTIMATE")
            counts["numerical_sample_rate_rows"]+=1
            if r["source_clock_ceiling_hz"] is not None:
                counts["source_absolute_rate_rows"]+=1
                known.add(name)
        if t.get("zero_skew_hold_closed") is False: assert rate is None
        if t.get("setup_ceiling_hz"):
            counts["timed_mixed_paths" if t.get("pwm_pio_ceiling_hz") else "timed_dedicated_paths"]+=1
        if r["hardware"]!="NOT_TESTED": raise AssertionError("Unexpected hardware qualification")
        row=dict(devices=devices,implementation=r["method"],variant=r["variant"],samples_per_s=rate,
                 selection=r["selection_basis"],price_scope=(r["component_quote"] or {}).get("scope"),
                 usd_micros_at_100=(r["component_quote"] or {}).get("micros") if (r["component_quote"] or {}).get("quantity_per_sku")==100 else None)
        if r.get("throughput_margin_ratio"): row["source_margin"]=r["throughput_margin_ratio"]
        if t: row["package_timing"]={k:t[k] for k in ("setup_period_ps_at_zero_skew","critical_path",
            "max_capture_minus_launch_skew_ps_for_hold","limiting_hold_endpoint","input_setup_ps","input_hold_ps","clock_to_published_pad_max_ps","reason") if k in t}
        record["models"].append(row)
    services=report["allocation"]["linked_services"]
    for s in services:
        t=s["path_analysis"]["conditional"]
        assert t["maximum_estimated_sampling_hz"]==s["settings"]["clock_hz"]//t["minimum_period_clocks"]
        assert s["path_analysis"]["image_audit"]["external_work_calls"]==0
        for tag in ("elf","uf2","disassembly"):
            assert hashlib.sha256((folder/s[tag]["path"]).read_bytes()).hexdigest()==s[tag]["sha256"]
    assert len(services)==2
    record["linked_images"]=[dict(board=s["board"],uf2_sha256=s["uf2"]["sha256"],elf_sha256=s["elf"]["sha256"],timing=s["path_analysis"]["conditional"]) for s in services]
    record["linked_ports"] = []
    for config in report["allocation"]["configurations"]:
        port = config.get("linked_port")
        if port is None:
            continue
        assert hashlib.sha256((folder/port["elf"]).read_bytes()).hexdigest() == port["elf_sha256"]
        work = port["conditional"]
        assert work["maximum_estimated_sampling_hz"] == config["timing"]["clock_hz"] // work["minimum_period_clocks"]
        record["linked_ports"].append(dict(device=config["devices"], evidence=port))
    if name in ("pwm","pulse","serial","tally","vote"):
        assert len(record["linked_ports"]) == 2
pwm={next(iter(r["devices"])):r["samples_per_s"] for r in rows["pwm"]["models"] if len(r["devices"])==1 and r["samples_per_s"] is not None}
assert all(pwm.get(k,0)>0 for k in ("RP2040","RP2350A","AVR32DA28","STM32G031K8"))
def package(case,n):
    return next(r for r in rows[case]["models"] if sum(r["devices"].values())==n and "package_timing" in r and r["package_timing"].get("setup_period_ps_at_zero_skew"))
assert package("parallel",5)["package_timing"]["setup_period_ps_at_zero_skew"]==19500+26500+6500
assert package("parallel",5)["samples_per_s"]==10_000_000
for name,n in [("parallel",22),("hold6",8),("serial",20)]:
    assert package(name,n)["package_timing"]["max_capture_minus_launch_skew_ps_for_hold"]==-500
mixed = [r for r in rows["parallel"]["models"] if r["devices"].get("RP2040") and len(r["devices"])>1]
pair = next(r for r in mixed if r["devices"].get("SN74LVC1G74")==2)
assert pair["samples_per_s"] == 3_750_000
assert pair["package_timing"]["setup_period_ps_at_zero_skew"] == 9500
assert all(r["samples_per_s"] is None for r in mixed if "SN74LV161A" in r["devices"])
assert known=={"meter"}
counts.update(unique_priced_part_lists=len(priced_sets),absolute_source_programs=len(known),reports=len(rows),board_measurements=0,guaranteed_board_speeds=0)
a.output.write_text(json.dumps(dict(scope="Initialized sample-throughput scenarios. One row counts one implementation variant on one input.",counts=dict(counts),programs=rows),indent=2)+"\n")
print(dict(counts))
