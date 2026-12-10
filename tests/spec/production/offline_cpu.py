"""Replay frozen disassemblies with an empty executable search path. Run from repo root."""
import argparse
from collections import Counter
from fractions import Fraction
from html.parser import HTMLParser
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = set()
        self.targets = set()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "a" and attrs.get("href", "").startswith("#model-"):
            self.targets.add(attrs["href"][1:])


def read(path):
    return json.loads(path.read_bytes())


def run(cli, listing, output, empty, compact):
    subprocess.run([cli, "spec", listing.resolve(), "-o", output.resolve()],
                   cwd=empty.parent, env={"PATH": str(empty), "HOME": str(empty.parent), "LANG": "C"},
                   check=True, stdout=subprocess.DEVNULL)
    report = read(output / "report.json")
    if compact:
        assert sorted(x.name for x in output.iterdir()) == ["report.html", "report.json"]
        links = Links()
        links.feed((output / "report.html").read_text())
        assert links.targets <= links.ids, links.targets - links.ids
        allocation = report["allocation"]
        for c in allocation["configurations"]:
            assert "assessment" in c
            if c.get("unassigned"):
                assert not c["assessment"]["resources_assigned"]
                assert not c["assessment"]["throughput_screen_eligible"]
        for setting in allocation["frequency_selection"]["settings"]:
            assert allocation["prototype_choices"][setting["choice"]]["assessment"]["throughput_screen_eligible"]
        assert not allocation.get("linked_services")
        assert not any(c.get("linked_port") for c in report["allocation"]["configurations"])
    return report


def summary(report):
    a = report["allocation"]
    models = [c for c in a["configurations"] if
              (c.get("internal_cpu_model") or {}).get("evidence") == "OPERATION_ESTIMATE"]
    return dict(quantified=bool(a["frequency_selection"]["settings"]), cpu_estimated=len(models),
                placements=any(c.get("unassigned") == [] for c in a["configurations"]),
                historical_fail=bool(report["historical_source_startup"]))


def fit(hz, cycles, counts, div_max, rate):
    ticks = Fraction(hz, 1) / rate
    return ticks.denominator == 1 and ticks >= cycles and any(
        ticks.numerator % d == 0 and counts[0] <= ticks // d <= counts[1]
        for d in range(1, div_max + 1))


def compare(report, ref, prices, rates):
    assert ref["machine_sha256"] == report["machine_sha256"]
    baselines = {("RP2040" if x["board"] == "pico" else "RP2350A"): x["timing"]
                 for x in ref["linked_images"]}
    baselines.update((next(iter(x["device"])), x["evidence"]["conditional"])
                     for x in ref["linked_ports"])
    rows = {}
    for c in report["allocation"]["prototype_choices"]:
        if c["performance"]["evidence"] != "OPERATION_ESTIMATE":
            continue
        assert c["assessment"]["throughput_screen_eligible"]
        chip, = c["devices"]
        b = baselines[chip]
        p = c["performance"]
        rows[chip] = dict(clock_hz=p["sample_clock_hz"], estimate_cycles=c["estimated_period_cycles"],
                          linked_cycles=b["minimum_period_clocks"], estimate_hz=c["modeled_sample_ceiling_hz"],
                          linked_hz=b["maximum_estimated_sampling_hz"],
                          estimate_bom=c["prices"]["production_bom"]["component_subtotal_micros"],
                          linked_bom=prices.get(chip, c["prices"]["production_bom"]["component_subtotal_micros"]),
                          estimated_counts=p["period_counts"], estimated_div=p["hardware_divider_range"][1],
                          linked_counts=b["discrete_period_counts"])
    assert rows.keys() == baselines.keys()
    counters = Counter()
    selections = {}
    for rate in rates:
        options = [[], []]
        for chip, r in rows.items():
            estimated = fit(r["clock_hz"], r["estimate_cycles"], r["estimated_counts"], r["estimated_div"], rate)
            linked = fit(r["clock_hz"], r["linked_cycles"], r["linked_counts"], 1, rate)
            counters["tested_chip_rates"] += 1
            counters["optimistic"] += estimated and not linked
            counters["pessimistic"] += linked and not estimated
            for ok, group, price in zip((estimated, linked), options, (r["estimate_bom"], r["linked_bom"])):
                if ok:
                    group.append((price, chip))
        def cheapest(group):
            return sorted(chip for price, chip in group if price == min(x[0] for x in group))
        choices = [cheapest(group) for group in options]
        counters["same_recommendation"] += choices[0] == choices[1]
        counters["both_empty"] += not any(choices)
        selections[str(rate)] = choices
    for r in rows.values():
        # Test the faster model's boundary as well as the predetermined product rates.
        # Both reference timers support DIV=1. Record a fractional-rate counterexample.
        boundary = Fraction(r["clock_hz"], min(r["estimate_cycles"], r["linked_cycles"]))
        e = fit(r["clock_hz"], r["estimate_cycles"], r["estimated_counts"], r["estimated_div"], boundary)
        b = fit(r["clock_hz"], r["linked_cycles"], r["linked_counts"], 1, boundary)
        r["boundary_hz"] = str(boundary)
        r["at_boundary"] = [e, b]
        counters["optimistic_boundaries"] += e and not b
        counters["pessimistic_boundaries"] += b and not e
    return dict(cpu_pairs=rows, exact_rate_selections=selections, comparisons=dict(counters))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("baseline_cli", type=Path, help="Unmodified 85d4fb6 executable")
    parser.add_argument("reports", type=Path)
    parser.add_argument("summary", type=Path)
    args = parser.parse_args()
    cli, old = args.cli.resolve(), args.baseline_cli.resolve()
    results = {"source_baseline": "85d4fb604dc7be5532cf377a88fdd2d0832f55cd", "cohorts": {}, "examples": {}}
    refs = read(Path("docs/baseline/bio2spec-cross-chip.json"))["programs"]
    sized = read(Path("docs/baseline/bio2spec-selection.json"))["services"]
    rates = [Fraction(x) for x in (1000, "3906.25", 10000, 40000, 200000, 1000000)]
    results["method"] = ("Each fixed sample rate must fit the modeled work and an exact integer timer setting. "
        "Compare the cheapest complete 100-unit CPU BOM over the common chip set. RP offline uses PWM wrap "
        "and the reference flash BOM; linked uses SysTick and the sized image BOM. All results cover initialized "
        "logic. False classifications are relative to the linked conditional scenario. No board measurements.")
    examples = Path("docs/chip-selection")
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        empty = work / "empty"
        empty.mkdir()
        with tarfile.open("docs/baseline/bio2spec-cover-evidence.tar.xz") as archive:
            for cohort in ("independent", "held-out", "development"):
                for number in range(1, 13):
                    key = f"{cohort}/{number}"
                    raw = archive.extractfile(f"{key}/program.dis").read()
                    listing = work / key / "anonymous.dis"
                    listing.parent.mkdir(parents=True)
                    listing.write_bytes(raw)
                    with tempfile.TemporaryDirectory(dir=work) as scratch:
                        out = Path(scratch)
                        before = summary(run(old, listing, out / "old", empty, False))
                        current = run(cli, listing, out / "new", empty, True)
                        after = summary(current)
                    assert before["historical_fail"] == after["historical_fail"]
                    result = {"before": before, "after": after}
                    if not after["quantified"]:
                        result["unrated_scope"] = current["source_assessment"]["semantic_scope"]
                        result["reason"] = current["functions"]["residual"]
                    results["cohorts"][key] = result
        # Keep the image fixed while changing only the associated host clock.
        first_fail = next(k for k,v in results["cohorts"].items() if v["after"]["historical_fail"])
        probe = work / "startup-control"
        probe.mkdir()
        (probe / "meter.dis").write_bytes((work / first_fail / "anonymous.dis").read_bytes())
        original = (examples / "meter/bio2rtl.toml").read_text()
        for quantum, relation in [(256, "SAME_QUANTUM"), (257, "DIFFERENT_QUANTUM")]:
            (probe / "bio2rtl.toml").write_text(original.replace("16777216", str(quantum << 16)))
            r = run(cli, probe/"meter.dis", probe/"out", empty, True)
            assert r["historical_source_startup"]["status"] == "FAIL"
            assert r["source_assessment"]["historical_quantum_relation"] == relation
            assert r["allocation"]["frequency_selection"]["source_startup_discrepancy"] == (quantum == 256)
        pulse = work / "pulse.dis"
        with tarfile.open("docs/baseline/bio2spec-generality-evidence.tar.xz") as archive:
            pulse.write_bytes(archive.extractfile("variants/trigger_pulse.dis").read())
        inputs = dict(pwm=examples/"pwm/program.dis", meter=examples/"meter/meter.dis",
                      parallel=examples/"parallel/parallel.dis", hold6=work/"independent/1/anonymous.dis",
                      serial=work/"development/8/anonymous.dis", hold=work/"development/2/anonymous.dis",
                      vote=work/"development/1/anonymous.dis", pulse=pulse, tally=work/"held-out/5/anonymous.dis")
        for name, dis in inputs.items():
            report = run(cli, dis, args.reports/name, empty, True)
            if name == "meter":
                period = report["allocation"]["frequency_selection"]
                source_period = period["configured_sample_period_seconds"]
                for s in period["configured_settings"]:
                    perf = report["allocation"]["prototype_choices"][s["choice"]]["performance"]
                    assert s["count"] * s["divider"] * source_period["denominator"] == perf["sample_clock_hz"] * source_period["numerator"]
                assert period["configured_settings"]
            prices = {("RP2040" if s["board"] == "pico" else "RP2350A"): s["bom_usd_micros"] for s in sized[name]}
            results["examples"][name] = compare(report, refs[name], prices, rates)
        # Exercise the actual full-implementation selector with the same input
        # and three recovered host periods from the published linked sweep.
        controls = read(Path("docs/baseline/bio2spec-selection.json"))["host_rate_control"]
        control_dir = work / "pwm-control"
        control_dir.mkdir()
        (control_dir / "program.dis").write_bytes(inputs["pwm"].read_bytes())
        fixture = (examples / "meter/bio2rtl.toml").read_text()
        cpu = next(c for c in read(args.reports/"pwm/report.json")["allocation"]["configurations"]
                   if c.get("internal_cpu_model"))
        pins = cpu["assignments"][0]["gpio_bio_to_package"]
        io = ", ".join(f'{{name="GPIO{bit}", gpio={bit}}}' for bit in sorted(map(int, pins)))
        fixture = fixture[:fixture.index("io =")] + f"io = [{io}]\n" + fixture[fixture.index("[clock]"):]
        results["configured_pwm_control"] = []
        for point in controls:
            rate = point["test_host_rate_hz"]
            config = (fixture.replace("meter.dis", "program.dis").replace("1000000", "80000000")
                      .replace("16777216", str((80_000_000 // rate) << 16)))
            (control_dir / "bio2rtl.toml").write_text(config)
            r = run(cli, control_dir/"program.dis", control_dir/"out", empty, True)
            assert r["machine_sha256"] == refs["pwm"]["machine_sha256"]
            allocation = r["allocation"]
            f = allocation["frequency_selection"]
            assert Fraction(**f["configured_sample_period_seconds"]) == Fraction(1, rate)
            cheapest, = f["configured_source"]["cheapest_complete_bom"]
            chosen, = cheapest["choices"]
            row = allocation["prototype_choices"][chosen]
            setting = next(s for s in f["configured_settings"] if s["choice"] == chosen)
            results["configured_pwm_control"].append(dict(sample_hz=rate, ordinary_choice=row["devices"],
                method=row["method"], evidence=row["performance"]["evidence"], divider=setting["divider"],
                count=setting["count"], bom_usd_micros=cheapest["micros"], linked_choice=point["first_prototype"]))
    for when in ("before", "after"):
        rows = [v[when] for v in results["cohorts"].values()]
        results[when] = {k: sum(bool(x[k]) for x in rows) for k in rows[0]}
        results[when]["reports"] = len(rows)
    totals = Counter()
    for e in results["examples"].values():
        totals.update(e["comparisons"])
    results["comparison_totals"] = dict(totals)
    args.summary.parent.mkdir(parents=True, exist_ok=True)
    args.summary.write_text(json.dumps(results, indent=2, sort_keys=True)+"\n")
    print(results["before"], results["after"], results["comparison_totals"])


if __name__ == "__main__":
    main()
