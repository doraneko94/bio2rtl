"""Summarize an ordinary offline cohort without changing the frozen unit scorer."""
import argparse
from collections import Counter
import json
from pathlib import Path
import statistics
import sys

CIRCUITS = Path(__file__).resolve().parents[1] / "circuits"
sys.path.insert(0, str(CIRCUITS))
from mapping_evidence import score


def category(n):
    return "one" if n == 1 else "two_to_three" if n <= 3 else "four_to_nine"


def summarize(run):
    checks = json.loads((run / "summary.json").read_bytes())
    units, frozen = score(run, CIRCUITS.parent / "cover" / "independent")
    sizes, rows, unit_rows = Counter(), {}, []
    fit_classes, partial_parts, high_function_units = Counter(), Counter(), []
    small_configurations = 0
    gpio_shortages = 0
    rejected_gpio_shortages = 0
    for key, result in sorted(checks.items()):
        report = json.loads((run / key / "report.json").read_bytes())
        screen = report["semiconductor_selection"]
        ics = screen["specialist_ics"]
        assert all(1 <= p["packages"] <= 9 for p in ics)
        priorities = [(p["coverage"] != "CONDITIONAL_WHOLE", p["auxiliary_logic_only"], p["packages"]) for p in ics]
        assert priorities == sorted(priorities)
        mcu = {p["part"]: p["status"] for p in screen["microcontrollers"]}
        for product in screen["microcontrollers"]:
            capacity = product["gpio_capacity"]
            if capacity is not None and screen["requirements"]["known_gpio_count"] > capacity:
                gpio_shortages += 1
                rejected_gpio_shortages += product["status"] == "INSUFFICIENT"
        cfg = report["allocation"]["configurations"]
        classes = {d["part"]: d["class"] for d in report["allocation"]["catalog_profiles"]}
        for config in cfg:
            products = config.get("devices", {})
            if products and all(part in classes and not classes[part].startswith(("MCU", "FPGA")) for part in products):
                assert sum(products.values()) < 10
                small_configurations += 1
        complete = [p["packages"] for p in ics if p["coverage"] == "CONDITIONAL_WHOLE"]
        rows[key] = dict(
            machine_sha256=report["machine_sha256"], mcu=mcu, profile=result["profile"],
            smallest_complete_assembly=min(complete, default=None),
            known_gpio=screen["requirements"]["known_gpio_count"],
            retained_internal_bits=screen["requirements"]["internal_state_bits"],
            sampled_proof=result["initialized_graph_check"],
            startup=report["source_assessment"]["startup"],
        )
        alternatives = screen["functional_substitutions"]
        fits = Counter(p["classification"] for p in [*ics, *alternatives])
        fit_classes.update(fits)
        partial = [p for p in [*ics, *alternatives] if p["classification"] == "PARTIAL_IMPLEMENTATION"
                   and not p.get("auxiliary_logic_only", False)]
        partial_parts.update({key: len(partial)})
        rows[key]["fit_classes"] = fits
        rows[key]["smallest_edge_or_assembly"] = min(complete + [
            p["packages"] for p in alternatives if p["classification"] in ("FULL_FUNCTION_MATCH", "ASSISTED_MATCH")
            and set(report["functions"]["features"]) == {p.get("function")}], default=None)
        if not key.startswith("held-out/"):
            continue
        for unit in units[key.split("/")[1]]["units"]:
            roots = set(unit["direct"])
            options = []
            for offered in ics:
                impl = cfg[offered["configuration_index"]]
                for assignment in impl["assignments"]:
                    if assignment.get("root") in roots and unit["width_correct"]:
                        options.append((offered["packages"], offered["devices"]))
            best = min(options, default=None, key=lambda item: item[0])
            additions = [p for p in alternatives if p.get("root") in roots and unit["width_correct"]
                         and p.get("width") == unit["bits"] and p["classification"] == "PARTIAL_IMPLEMENTATION"]
            if additions:
                high_function_units.append(dict(case=key, unit=unit["name"],
                    parts=[dict(part=p["part"], count=p["packages"]) for p in additions]))
            if best:
                sizes[category(best[0])] += 1
            unit_rows.append(dict(case=key, name=unit["name"], width=unit["bits"],
                direct=bool(roots), width_match=unit["width_correct"], smallest_cover=best))
    profiles = [row["profile"] for row in rows.values()]
    return dict(compatibility=dict(classes=fit_classes, partial_high_function_bindings=sum(partial_parts.values()),
        whole_small_by_assembly_or_edge_contract=sum(r["smallest_edge_or_assembly"] is not None for r in rows.values()),
        additional_width_matched_shift_units=high_function_units,
        scope="Counts are per input and distinct offered binding, including alternative implementations and partial roots. Multiple bindings can cover the same function. Edge-contract coverage requires matched input sampling and reset."),
        inputs=rows, frozen_score=frozen, unit_coverage=unit_rows, units_by_package_count=sizes,
        scope="For each width-matched frozen probe, use the smallest returned fixed-IC configuration with an assignment to a matching root. Counts include auxiliary control functions. Other roots in the same configuration can share packages. A partial cover does not implement the whole BIO.",
        input_counts=dict(total=len(rows), conditional_mcu=sum("CONDITIONAL" in r["mcu"].values() for r in rows.values()),
            conditional_or_design=sum(bool({"CONDITIONAL","DESIGN_CANDIDATE"} & set(r["mcu"].values())) for r in rows.values()),
            catalog_small_configurations=small_configurations,
            known_gpio_shortages=gpio_shortages, rejected_gpio_shortages=rejected_gpio_shortages,
            whole_small_assembly=sum(r["smallest_complete_assembly"] is not None for r in rows.values()),
            median_seconds=statistics.median(p["wall_seconds"] for p in profiles),
            max_seconds=max(p["wall_seconds"] for p in profiles), peak_rss_kib=max(p["peak_rss_kib"] for p in profiles)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.write_text(json.dumps(summarize(args.run.resolve()), indent=2) + "\n")
