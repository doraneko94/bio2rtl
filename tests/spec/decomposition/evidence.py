"""Validate the frozen experiment and prior hardware baselines before archiving evidence."""
import argparse
import hashlib
import html
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile
import zipfile

p = argparse.ArgumentParser()
p.add_argument("output", type=Path)
p.add_argument("baseline", type=Path)
p.add_argument("--baseline-state-bridge", type=Path)
p.add_argument("--previous-cycle-results", type=Path)
args = p.parse_args()
out, dest = args.output.resolve(), args.baseline.resolve()
root = Path(__file__).resolve().parents[3]
refs = root / "docs/baseline"
files = set()


def read(path):
    return json.loads(path.read_text())


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def selected(path):
    assert path.is_file(), path
    files.add(path)
    return path


def result(path):
    return read(selected(path))


def reports(path):
    r = result(path)
    directory = path.parent
    if "architecture" in r:
        import sys
        sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
        from report_parity import check
        check(directory)
        selected(directory / "report.html"); selected(directory / "architecture.svg")
    else:
        page = selected(directory / "report.html").read_text()
        embedded = page.rsplit("<summary>Full analysis and evidence</summary><pre>", 1)[1].split("</pre>", 1)[0]
        assert json.loads(html.unescape(embedded)) == r, path
    for cfg in r["allocation"]["configurations"]:
        if cfg.get("pico_sdk_startup_c"):
            selected(directory / cfg["pico_sdk_startup_c"])
        compiled = cfg.get("timing", {}).get("compiled_update") or {}
        if compiled.get("object_sha256"):
            assert digest(directory / compiled["object"]) == compiled["object_sha256"]
            selected(directory / compiled["disassembly"])
    for item in directory.iterdir():
        if item.is_file() and (item.suffix in (".c", ".dis", ".pio") or item.name.endswith(".pio.json")):
            selected(item)


def portable(data):
    return data.replace(str(out).encode(), b"build/spec-decomposition").replace(
        str(root).encode(), b".").replace(str(Path.home()).encode() + b"/", b"~/")


def test_counts(path):
    log = selected(path).read_text()
    totals = re.findall(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored", log)
    assert totals and "test result: FAILED" not in log, path
    return dict(zip(("passed", "failed", "ignored"), map(sum, zip(*(map(int, row) for row in totals)))))


previous = read(refs / "bio2spec-generality.json")
scores = result(out / "heldout/scores.json")
index = {
    "baseline_commit": "504d6eb13bbe99f4345471d10597a49b533ac024",
    "recognizer_freeze": scores["recognizer"], "expectations_commit": "c49598a",
    "implementation_commit": subprocess.check_output(
        ["git", "log", "-1", "--format=%H", "--", "src", "technology/deployment"], cwd=root, text=True
    ).strip(),
    "replayed_executable": result(out / "final-cohort/run-identity.json"),
    "scores": scores, "rust_before": test_counts(out / "before.log"),
    "rust_after": test_counts(out / "final-tests.log"),
    "multicore": result(out / "multicore/results.json"),
    "old_cohort": result(out / "previous-final/holdout.json"),
    "scale": result(out / "scale/scale.json"),
    "official_start": {}, "initialized_wide": {}, "timed": {}, "c_variants": {},
    "heldout_rtl": result(out / "heldout/official-results.json"),
    "cycle": {}, "ulx3s": {}, "firmware": {},
    "qualification": {"replacement_hardware": "NOT_TESTED", "wide_L4": "UNKNOWN",
                      "previous_startup_failures": 5, "firmware_service_wcet": "UNKNOWN"},
}
observed = index["heldout_rtl"]["status_by_image"]
assert set(observed) == {str(i) for i in range(1, 13)}
assert {i for i, row in observed.items() if row["status"] != "PASS"} == {"5"}
assert observed["5"]["first_difference"] == "pin mismatch at half-clock 933 expected data/OE 4096/4096 observed 0/4096"

for table in ("exits.tsv", "proofs.tsv", "matrix.tsv"):
    runs = dict(line.split() for line in selected(out / table).read_text().splitlines())
    assert runs and set(runs.values()) == {"0"}, (table, runs)
    index.setdefault("exit_codes", {}).update({k: int(v) for k, v in runs.items()})
for case, expected in previous["wide_initialized_L3"].items():
    observed = {}
    for mode in expected:
        observed[mode] = result(out / "wide-cpu" / mode / case / "joined/result.json")["levels"]
    assert observed == expected, case
    finite = result(out / "wide" / case / "result.json")
    assert finite["status"] == "PASS" and finite["transactions"] == 308
    pins = result(out / "transactions" / case / "pin-contract/result.json")
    assert pins["status"] == "PASS"
    index["initialized_wide"][case] = observed
for case, expected in previous["timed_tr1um"].items():
    folder = out / "timing" / case
    proof = result(folder / "published/sampled_proof.json")
    row = dict(cells=sum(proof["by_type"].values()), area_um2=proof["area_um2"],
               mapped_verilog_sha256=proof["mapped_verilog_sha256"], initialized_layouts={})
    for mode in expected["initialized_layouts"]:
        row["initialized_layouts"][mode] = result(folder / mode / "joined/result.json")["levels"]
        assert result(folder / mode / "official.json")["status"] == "PASS"
    assert row == expected, case
    index["timed"][case] = row
for case, ref in previous["c_alternatives"].items():
    folder = out / "c-variants" / case
    cells = read(folder / "published/circuit_specification.json")["standard_cells"]["core"]
    pins = result(folder / "pin-contract/result.json")
    assert pins["status"] == "PASS" and pins["mapped_sha256"] == ref["inductive_mapped_pins"]["mapped_sha256"]
    assert cells == ref["mapped_core"] and result(folder / "official.json") == ref["official_finite"], case
    layouts = {}
    for layout in ref["official_L3_reruns"]:
        mode = {"full-bank": "registered-bus-imem", "dabao-console": "registered-bus-dabao"}[layout]
        proof = out / "c-l3" / folder.name / mode
        assert result(proof / "official-level.json")["L3"] == "PASS"
        layouts[layout] = result(proof / "joined/result.json")["levels"]
    assert layouts == ref["official_L3_reruns"], case
    index["c_variants"][case] = dict(mapped_core=cells, initialized_layouts=layouts)
for case, ref in read(refs / "bio-cycle-gpio-order.json")["cases"].items():
    folder = out / "timing" / ("cycle_divider" if case == "divider" else "cycle_counter")
    proof = result(folder / case / "clocked_pad_proof.json")
    cells = read(folder / case / "circuit_specification.json")["standard_cells"]["core"]
    assert cells == ref["mapped_core"]
    for key in ("status","verilog_sha256","reference","reference_states","reference_transitions",
                "firmware_sha256","proof_basis","contract","mapped_product_states",
                "mapped_product_transitions","full_rtl_projection_proof"):
        assert proof[key] == ref["proof"][key], (case, key)
    direct = selected(folder / (case + "-direct.log")).read_text().splitlines()[-1]
    assert direct == previous["cycle_reruns"][case]["continuous_official_replay"]
    index["cycle"][case] = dict(mapped_core=cells, direct=direct, projection=proof["status"])
    table = folder / case / "cycle_verification/half_clock.txt"
    index["cycle"][case]["transition_table_sha256"] = digest(table)
    bridge_hash = ref["proof"]["reference_bridge_sha256"]
    if bridge_hash != proof["reference_bridge_sha256"]:
        if not args.baseline_state_bridge or not args.previous_cycle_results:
            raise ValueError("Supply the baseline bridge and previous cycle results for cross-checking")
        assert digest(args.baseline_state_bridge) == bridge_hash
        assert digest(args.previous_cycle_results / folder.name / case / table.parent.name / table.name) == digest(table)
        check = subprocess.run([args.baseline_state_bridge.resolve(), folder / case / "bio_program.bin",
                                "0", "65536" if case == "sync1" else "0", "cycle-replay", table,
                                "16", "18", str(proof["cold_boot_half_clocks"])],
                               capture_output=True, text=True, check=True)
        assert check.stdout.splitlines()[-1] == direct
        replay = folder / case / "baseline-bridge-replay.log"
        replay.write_text(check.stdout)
        selected(replay)
    index["cycle"][case].update(bridge_sha256=proof["reference_bridge_sha256"], baseline_bridge_sha256=bridge_hash)
for case, ref in previous["ulx3s"].items():
    folder = out / "fpga" / case
    core, bit = digest(folder / "core.sv"), digest(folder / "ulx3s-85/top.bit")
    assert core == ref["core_sv_sha256"] and bit == ref["ulx3s_bit_sha256"], case
    selected(folder / "ulx3s-85/stages.tsv")
    index["ulx3s"][case] = dict(core_sv_sha256=core, bit_sha256=bit)
for name in ("encoder-O1", "encoder-O2", "alarm", "fan", "index"):
    group = "optimizations" if name.startswith("encoder") else "previous-final"
    data = result(out / group / name / "official.json")
    assert data["status"] == ("NOT_REACHED_IN_TRACE" if group == "optimizations" else "PASS"), name
    index["official_start"][name] = data
for log in ("area.log", "placement-check.log", "release-regression.log", "final-clippy.log",
            "word-proofs.log", "cbmc.log", "multicore-final.log", "boot-and-samples.log",
            "wide-sat.log", "wide-transactions.log", "qualify.log", "fpga.log"):
    selected(out / log)
for group in ("word-proofs", "meter-proofs", "bom", "packages", "cascade", "boot-check"):
    for item in (out / group).rglob("*"):
        if item.suffix in (".log", ".json", ".v", ".ys", ".c"):
            selected(item)
assert len(list((out / "word-proofs").rglob("proof.log"))) == 7
for proof in (out / "word-proofs").rglob("proof.log"):
    assert "SUCCESS!" in proof.read_text(), proof
for proof in (out / "meter-proofs").glob("*/proof.log"):
    assert "VERIFICATION SUCCESSFUL" in proof.read_text(), proof
obs = result(out / "heldout/observations.json")
repeat = result(out / "final-cohort/observations.json")
assert len(obs) == len(repeat) == 12
for a, b in zip(obs, repeat):
    for k in ("id", "graph", "features", "connections", "conditional", "resource_complete",
              "native_sample_checks", "compiled_paths"):
        assert (k in a) == (k in b) and a.get(k) == b.get(k), (a["id"], k)
for group in ("heldout", "previous-final", "scale", "optimizations", "practical", "multicore",
              "variants", "legacy", "expander", "meter"):
    folder = out / group
    for path in folder.rglob("report.json"):
        reports(path)
    for path in folder.rglob("*"):
        if path.is_file() and (path.name in ("program.dis", "program.bin", "launch.jsonc", "official.json",
                                              "cost.tsv", "evaluation.json", "results.json", "rtl-host.log")
                               or path.suffix == ".dis" and path.parent == folder):
            files.add(path)
for path in (out / "timing").glob("*/peripherals/*/report.json"):
    reports(path)
for name in ("alarm", "index"):
    for board in ("pico", "pico2"):
        folder = out / "firmware" / (board + "-" + name)
        meta = selected(folder / "uf2-info.log")
        assert re.search(r"^\s*pico_board:\s+" + board + "$", meta.read_text(), re.M), folder
        index["firmware"][folder.name] = {ext: digest(folder / ("measure." + ext)) for ext in ("elf", "uf2")}
bundle = out / "pico-firmware.zip"
with zipfile.ZipFile(bundle, "w", compression=zipfile.ZIP_DEFLATED) as z:
    for board_app, images in index["firmware"].items():
        for ext in images:
            name = f"{board_app}/measure.{ext}"
            info = zipfile.ZipInfo(name)
            z.writestr(info, (out / "firmware" / name).read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
with zipfile.ZipFile(bundle) as z:
    for path in z.namelist():
        board_app, name = path.split("/")
        assert hashlib.sha256(z.read(path)).hexdigest() == index["firmware"][board_app][name.split(".")[-1]]
index["firmware_bundle"] = {"file": bundle.name, "sha256": digest(bundle)}
dest.mkdir(parents=True, exist_ok=True)
archive = dest / "bio2spec-decomposition-evidence.tar.xz"
with tarfile.open(archive, "w:xz", preset=3) as t:
    for path in sorted(files):
        data = path.read_bytes()
        if path.suffix != ".bin":
            data = portable(data)
        info = tarfile.TarInfo(str(path.relative_to(out)))
        info.size = len(data)
        t.addfile(info, io.BytesIO(data))
index["evidence"] = {"file": archive.name, "sha256": digest(archive), "files": len(files),
                     "matched_report_pairs": sum(item.name == "report.html" for item in files)}
(dest / "bio2spec-decomposition.json").write_bytes(portable((json.dumps(index, indent=2) + "\n").encode()))
print(index["rust_after"], index["evidence"], index["firmware_bundle"], flush=True)
