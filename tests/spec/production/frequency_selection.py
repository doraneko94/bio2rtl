"""Check the normal CLI, the linked image bounds, and the actual resistor/clock settings."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("reports", type=Path)
p.add_argument("cli", type=Path)
p.add_argument("held_out", type=Path, help="Previously evaluated program.dis files under numbered folders")
p.add_argument("summary", type=Path)
p.add_argument("--cohort", type=Path, action="append", default=[], help="Additional frozen inputs for the compiler-free CLI test")
args = p.parse_args()
cases = {}
for name in ("pwm", "meter", "parallel", "hold6", "serial", "vote", "hold", "pulse", "tally"):
    folder = args.reports / name
    report = json.loads((folder / "report.json").read_bytes())
    html = (folder / "report.html").read_text()
    headings = ["Recommended implementations", "Selection by operating frequency", "Extracted BIO functions",
                "Implementation details", "Timing and verification", "Sources and limitations"]
    positions = [html.index(f"<h2>{h}</h2>") for h in headings]
    assert positions == sorted(positions)
    alloc = report["allocation"]
    choices = alloc["prototype_choices"]
    selection = alloc["frequency_selection"]
    services = []
    for s in alloc["linked_services"]:
        fs = s["flash_sizing"]
        image = fs["image"]
        elf = folder / s["elf"]["path"]
        # The independent GNU objcopy output includes gaps and SRAM load images.
        assert 0 < image["flash_span_bytes"] == elf.with_suffix(".bin").stat().st_size < elf.stat().st_size
        assert image["initialized_sram_bytes"] > 0
        chosen, = [o for o in fs["options"] if o["part"] == fs["selected_part"]]
        assert chosen["erase_aligned_bytes"] >= image["flash_span_bytes"]
        assert chosen["capacity_bytes"] >= chosen["erase_aligned_bytes"]
        q = s["assembly_components_price"][0]
        services.append(dict(board=s["board"], image_bytes=image["flash_span_bytes"], flash=chosen["part"],
                             minimum_sector_bytes=chosen["erase_aligned_bytes"], bom_usd_micros=q["component_subtotal_micros"],
                             minimum_period_clocks=s["path_analysis"]["conditional"]["minimum_period_clocks"],
                             estimated_sample_hz=s["path_analysis"]["conditional"]["maximum_estimated_sampling_hz"]))
    assert len(services) == 2
    ranges = []
    for band in selection["bands"]:
        obj = band["objectives"]
        for group in obj["cheapest_complete_bom"]:
            ids = group["price_order_subject_to_exact_setting"]
            assert all(i in obj["eligible"] for i in ids)
            assert group["micros"] == min(choices[i]["prices"]["production_bom"]["component_subtotal_micros"] for i in ids)
        assert all((choices[i]["package_paths"] or {}).get("zero_skew_hold_closed") is not False for i in obj["eligible"])
        ranges.append(dict(min_hz=band["sample_hz_min"], max_hz=band["sample_hz_max"],
                           cheapest=[choices[i]["devices"] for group in obj["cheapest_complete_bom"] for i in group["choices"]]))
    cases[name] = dict(image=report["machine_sha256"], services=services, frequency_bands=ranges)
    if name == "parallel":
        five, = [row for row in choices if "LTC6900" in row["devices"] and sum(row["devices"].values()) == 5]
        path = five["package_paths"]
        assert path["async_input_at_installed_nominal"]["high_low_strictly_longer_than_ps"] == 10_007_500
        assert path["async_input_at_modeled_ceiling"]["high_low_strictly_longer_than_ps"] == 107_500
        assert five["prices"]["production_bom"] is None and five["prices"]["partial_board_subtotal"]
    if name == "meter":
        ids = selection["configured_source"]["cheapest_complete_bom"][0]["choices"]
        assert choices[ids[0]]["devices"] == {"RP2040": 1}
    if name == "pwm":
        for rate, device in [(10_000,"AVR32DA28"),(40_000,"STM32G031K8"),(200_000,"RP2040")]:
            band = next(b for b in ranges if b["min_hz"] <= rate and (b["max_hz"] is None or rate <= b["max_hz"]))
            assert {device: 1} in band["cheapest"]
        assert not ranges[-1]["cheapest"]

offline = []
with tempfile.TemporaryDirectory() as td:
    directory = Path(td)
    (directory / "empty").mkdir()
    env = {**os.environ, "PATH": str(directory/"empty")}
    for k in ("PICO_SDK_PATH", "BIO2RTL_PORT_PACKS"):
        env.pop(k, None)
    for dis in [p for cohort in [args.held_out, *args.cohort] for p in sorted(cohort.glob("*/program.dis"))]:
        listing = directory / "input.dis"
        listing.write_bytes(dis.read_bytes())
        subprocess.run([args.cli.resolve(),"spec",listing],cwd=directory,env=env,check=True,stdout=subprocess.DEVNULL)
        report = json.loads((directory/"build/spec/report.json").read_bytes())
        alloc = report["allocation"]
        assert not alloc.get("linked_services")
        assert all(c.get("linked_port") is None for c in alloc["configurations"])
        assert alloc["frequency_selection"]["bands"] and report["product_qualification"] == "NOT_TESTED"
        offline.append(dict(cohort=dis.parent.parent.name, case=dis.parent.name, image=report["machine_sha256"], settings=len(alloc["frequency_selection"]["settings"]),
                            discrepancy=report["historical_source_startup"] is not None))
assert len(offline) >= 12
args.summary.write_text(json.dumps(dict(cases=cases, compilerless=offline),indent=2)+"\n")
print(f"{len(cases)} normal CLI reports, {len(offline)} offline inputs, {2*len(cases)} linked flash footprints")
