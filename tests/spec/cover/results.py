"""Build the selection evidence from actual reports, linked code and proof logs."""
import argparse
from collections import Counter
import html
import io
import json
from pathlib import Path

import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from report_parity import check as check_report
import tarfile
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent / "circuits"))
from evidence import digest, read, regression


def candidate(config):
    fields = ("implementation", "partition_mode", "devices", "assignments", "unassigned",
              "residual_operation_nets", "status", "chip_count", "service_path",
              "decision_scope", "qualification")
    return {key: config[key] for key in fields if key in config}


def summarize(folder):
    scores = read(folder / "unit-scores.json")
    rows = []
    counts = Counter()
    for case in read(folder / "observations.json"):
        i = case["id"]
        scored = scores[str(i)]
        units = scored["units"]
        report = read(folder / str(i) / "analysis/report.json")
        configs = report["allocation"]["configurations"]
        direct = [unit for unit in units if unit["direct"]]
        mapped = [u for u in direct if u["assigned"]]
        counts.update(units=len(units), directly_typed=len(direct),
                      distinct_single_typed_root=sum(len(u["direct"]) == 1 for u in direct),
                      correct_width=sum(u["width_correct"] for u in direct),
                      reviewed_signal=sum(bool(u["direct"] or u["reconstructed"]) for u in units),
                      any_placement=len(mapped), initialized_cpu=int(case["native_sample_checks"] == 9073),
                      unconditional_match_claims=sum(c["status"] in ("MATCH", "MATCH WITH ADAPTER") for c in configs))
        for category in ("fixed IC", "MCU peripheral", "PIO"):
            counts[category] += sum(any(category in dest for dest in u["assigned"].values()) for u in mapped)
        cpu_report = folder / str(i) / "cpu/report.json"
        cpu_paths = []
        if cpu_report.is_file():
            cpu_paths = [dict(devices=x["devices"], mode=x.get("partition_mode", "CPU"), service=x["service_path"])
                         for x in read(cpu_report)["allocation"]["configurations"] if x.get("service_path")]
        bindings = [candidate(c) for c in configs if c.get("implementation") == "Catalog subgraph cover"]
        methods = sorted({c.get("implementation", "catalog") for c in configs if c["devices"] and not c["unassigned"]})
        rows.append({"id": i, "application": case["purpose"], "bytes": case["bytes"], "cores": case["cores"],
                     "direct": [u["name"] for u in direct], "units": units, "complete_initialized_methods": methods,
                     "partial_catalog_bindings": bindings, "compiled_service_paths": cpu_paths, "test_samples_c": case["native_sample_checks"],
                     "retired_only": scored["retired_only"], "wall_s": case["seconds"], "rss_KiB": case["peak_rss_KiB"]})
    return {"counts": dict(counts), "cases": rows}


def build_index(r, refs):
    result = {"regression": regression(r, refs, (134,135)),
              "comparison": {tag: summarize(r / tag) for tag in ("control", "held-out")},
              "previous_nine": read(r / "independent/group-review.json"),
              "from_start": {name: read(r / name / "official-results.json")["status_by_image"]
                             for name in ("development", "independent", "held-out")},
              "boot_diagnostics": {f.parent.name: read(f) for f in sorted((r/"probes").glob("*/result.json"))},
              "linked": read(r / "firmware/linked.json")}
    baseline = read(HERE / "independent/manifest.json")
    assert len(baseline["inputs"]) == 12
    assert read(r / "held-out/run-identity.json")["reference_recognizer_commit"] == baseline["recognizer"]
    for case in baseline["inputs"]:
        for group in ("held-out", "control"):
            f = r / group / str(case["id"]) / "program.bin"
            assert digest(f) == case["machine_sha256"] and f.stat().st_size == case["bytes"]
    result["recognizer_commit"] = baseline["recognizer"]
    result["large"] = {}
    for name in ("before", "selection-cli"):
        graph = read(r / ("large-" + name) / "report.json")["functions"]
        cuts = graph["circuits"]
        types = Counter(v["kind"] for v in cuts["nets"].values())
        result["large"][name] = {"bytes": (r/"scale/filter/4096/program.bin").stat().st_size,
            "word_nodes":len(graph["evidence"]["word_transfer"]["nodes"]), "retained_nets":len(cuts["nets"]),
            "by_kind":dict(types), "groups": len(cuts.get("groups",[])), "residual":graph["residual"],
            "elapsed_s_and_max_rss_KiB":[(r/f"{name}-{i}.tsv").read_text().split() for i in range(1,4)]}
    result["legacy_label_score"] = [{key: val for key,val in v.items() if key != "cases"}
                                      for v in read(r/"development/scores.json")["cohorts"]]
    result["autonomous_blink_trace"] = read(r/"previous-final/blink/official.json")
    result["alternate_blink_trace"] = read(r/"previous-final/blink/quantum64.json")
    result["large_exhaustive"] = {k:read(r/"large-selection-cli/exhaustive-support"/(k+"-result.json"))
                                  for k in ("cut","nets")}
    assert all(x["assignments"]==65536 and x["counterexamples"]==0 for x in result["large_exhaustive"].values())
    result["workloads"] = {}
    for cohort in ("development", "independent", "held-out"):
        suite = r/cohort
        checks = {}
        for image in range(1,13):
            folder=suite/str(image)/"analysis"
            report=read(folder/"report.json")
            supported = (folder/"sampled-circuits.sv").exists()
            for log in ("net-proof.log","cut-proof.log","publication-proof.log"):
                assert (folder/log).exists() == supported
            for f in [folder/"publication-proof.log",folder/"cut-proof.log", folder/"net-proof.log", folder/"binding-proof.log",
                      *sorted((folder/"worker-proofs").glob("*.log"))]:
                if f.exists():
                    assert "SUCCESS!" in f.read_text(), f
                    checks[f.relative_to(suite).as_posix()] = "PASS"
            configs=report["allocation"]["configurations"]
            result["workloads"][f"{cohort}/{image}"] = {
                "features": report["functions"]["features"], "groups": (report["functions"].get("circuits")
                       or report["functions"]["evidence"].get("retired_read_circuits") or {}).get("groups", []),
                "considered_configurations":len(configs),
                "report":f"{cohort}/{image}/analysis/report.html",
                "binding_proof":(folder/"binding-proof.log").exists(),
                "reconnected_step_proof":(folder/"cut-proof.log").exists(),
                "physical_test":report["physical_test"]}
        result.setdefault("local_proofs", {})[cohort]=checks
    return result


def save(r, refs, output, repeat, firmware):
    index = build_index(r, refs)
    if repeat:
        checks = ("unit-scores.json", "official-results.json")
        for name in checks:
            assert (repeat/name).read_bytes() == (r/"held-out"/name).read_bytes()
        index["repeat_evaluation_sha256"] = {name:digest(repeat/name) for name in checks}
    if firmware:
        rebuilt = read(firmware/"linked.json")
        for board, original in index["linked"].items():
            for symbol in ("bio_step_symbol","start_bio_sampled_symbol"):
                assert rebuilt[board][symbol] == original[symbol]
            assert digest(firmware/board/"measure.uf2") == original["sha256"]["measure.uf2"]
        index["repeat_uf2_sha256"] = {key:v["sha256"]["measure.uf2"] for key,v in rebuilt.items()}
    files=set()
    for name in ("development","independent","held-out","control","large-selection-cli","large-before"):
        for f in (r/name).rglob("*"):
            if f.is_file() and f.suffix in (".bin",".dis",".c",".pio",".sv",".v",".tsv",".csv",".json",".html",".log") and f.name not in ("imem.bin","spec.log"):
                if "exhaustive-support" in f.parts and not f.name.endswith("-result.json"):
                    continue
                files.add(f)
    pairs = [f for f in files if f.name=="report.html"]
    for f in pairs:
        check_report(f.parent)
        if (f.parent/"architecture.svg").exists(): files.add(f.parent/"architecture.svg")
    index["verified_html_json_pairs"] = len(pairs)
    archive_firmware = r/"pico-firmware.zip"
    with zipfile.ZipFile(archive_firmware,"w") as z:
        for build,v in index["linked"].items():
            for name,expected in v["sha256"].items():
                f=r/"firmware"/build/name
                assert digest(f)==expected
                z.writestr(zipfile.ZipInfo(build+"/"+name),f.read_bytes(),compress_type=zipfile.ZIP_DEFLATED)
    index["firmware_zip_sha256"]=digest(archive_firmware)
    for pattern in ("rc-*.log","before.log","areas.log","word-proofs.log","cbmc.log","net-proofs.log","shared-timer.log",
                    "release-regression.log","qualify.log","exits.tsv","replays.tsv","linked.log","*-official*.log",
                    "eda/status","*-?.tsv","firmware/linked.json","firmware/*/linked-*.dis","firmware/*/uf2.log",
                    "net-harness-diagnostic/*","negative/*/*.json","multicore/results.json","previous-final/blink/official.json","previous-final/blink/quantum64.json","previous-final/blink/program.dis","negative/*/*.log","probes/*/result.json",
                    "optimizations/encoder-*/official.json","negative/*/*.sv","negative/*/*.v","negative/*/*.c",
                    "variants/*/binding-*","variants/*/report.json","previous-final/holdout.json","packages/*","bom/*",
                    "cascade/*.v","cascade/*.log","word-proofs/**/proof.log","meter-proofs/*/proof.log",
                    "eda/*-composition/*/result.json","eda/*/registered-bus-sampled*/joined/result.json",
                    "eda/c-official/Os/*/*/joined/result.json","eda/*/*/clocked_pad_proof.json"):
        files.update(f for f in r.glob(pattern) if f.is_file() and "retry" not in f.name and f.name!="held-official.log")
    def portable(data):
        return data.replace(str(r).encode(),b"build/spec-cover").replace(str(ROOT).encode(),b".").replace(str(Path.home()).encode()+b"/",b"~/")
    summary=output/"bio2spec-cover.json"
    summary.write_bytes(portable((json.dumps(index,indent=2)+"\n").encode()))
    archive=output/"bio2spec-cover-evidence.tar.xz"
    with tarfile.open(archive,"w:xz",preset=3) as t:
        for f in sorted(files | {summary}):
            data=f.read_bytes()
            if f.suffix!=".bin":
                data=portable(data)
            key="verified.json" if f==summary else f.relative_to(r).as_posix()
            i=tarfile.TarInfo(key)
            i.size=len(data)
            t.addfile(i,io.BytesIO(data))
    print(len(files)+1,"files;",len(pairs),"matched report pairs;",digest(archive),archive)


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("build",type=Path)
    p.add_argument("--output",type=Path,default=ROOT/"docs/baseline")
    p.add_argument("--repeat-directory",type=Path)
    p.add_argument("--rebuilt-firmware",type=Path)
    a=p.parse_args()
    save(a.build.resolve(), ROOT/"docs/baseline",a.output.resolve(),a.repeat_directory,a.rebuilt_firmware)
