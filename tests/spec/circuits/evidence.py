"""Check regression outputs and pack the reviewed reports, inputs and proofs."""
import argparse
import hashlib
import html
import io
import json
import re
import tarfile
import zipfile
from pathlib import Path


def read(file):
    return json.loads(file.read_text())


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def regression(root, refs, expected_test_counts=(132, 134)):
    prior = read(refs / "bio2spec-decomposition.json")
    hardware = read(refs / "hackathon-qualification.json")
    eda = root / "eda"
    rows = {}
    for name, modes in prior["initialized_wide"].items():
        for mode, expected in modes.items():
            got = read(eda / (mode + "-composition") / name / "result.json")
            assert got["levels"] == expected and got["status"] == "PASS"
        assert read(eda / "inputs" / name / "result.json")["transactions"] == 308
        assert read(eda / "wide" / name / "pin-contract/result.json")["status"] == "PASS"
    for name, previous in prior["timed"].items():
        f = eda / name
        proof = read(f / "published/sampled_proof.json")
        assert sum(proof["by_type"].values()) == previous["cells"]
        for key in ["area_um2", "mapped_verilog_sha256"]:
            assert proof[key] == previous[key]
        for mode, levels in previous["initialized_layouts"].items():
            assert read(f / mode / "joined/result.json")["levels"] == levels
    for name, previous in prior["c_variants"].items():
        f = eda / "alternative" / name
        cells = read(f / "published/circuit_specification.json")["standard_cells"]["core"]
        pins = read(f / "pin-contract/result.json")
        assert cells == previous["mapped_core"]
        assert pins["status"] == "PASS" and pins["mapped_sha256"] == hardware["c_areas"][name]["mapped_sha256"]
        official = read(f / "official.json")
        assert official["status"] == "PASS" and official["transactions"] == 308
    for key, pattern, expected in [
            ("wide_L3", "*-composition/*/result.json", 10),
            ("timed_L3", "*/registered-bus-sampled*/joined/result.json", 6),
            ("alternate_C_L3", "c-official/Os/*/*/joined/result.json", 8)]:
        files = sorted(eda.glob(pattern))
        assert len(files) == expected, (key, files)
        rows[key] = {str(f.relative_to(eda)): read(f)["levels"] for f in files}
        assert all(row["L3"] == "PASS" for row in rows[key].values())
    rows["cycles"] = {}
    for name, old in prior["cycle"].items():
        f = eda / ("cycle_divider" if name == "divider" else "cycle_counter")
        proof = read(f / name / "clocked_pad_proof.json")
        cells = read(f / name / "circuit_specification.json")["standard_cells"]["core"]
        direct = (f / (name + "-direct.log")).read_text().splitlines()[-1]
        h = digest(f / name / "cycle_verification/half_clock.txt")
        assert (cells, direct, h, proof["status"]) == (old["mapped_core"], old["direct"], old["transition_table_sha256"], "PASS")
        assert proof["reference_bridge_sha256"] in {old["bridge_sha256"], old["baseline_bridge_sha256"]}
        rows["cycles"][name] = {"cells": cells, "direct": direct, "transition_table_sha256": h,
                                "reference_bridge_sha256": proof["reference_bridge_sha256"],
                                "full_rtl_projection_proof": proof["full_rtl_projection_proof"]}
    rows["ulx3s"] = {}
    for name, previous in prior["ulx3s"].items():
        f = root / "fpga" / name
        observed = {"core_sv_sha256": digest(f / "core.sv"), "bit_sha256": digest(f / "ulx3s-85/top.bit")}
        assert observed == previous, name
        rows["ulx3s"][name] = observed
    counts = []
    for log in ("before.log", "rc-rust.log"):
        full = (root / log).read_text()
        assert "test result: FAILED" not in full and "0 ignored" in full
        counts.append(set(re.findall(r"^test (.+) \.\.\. ok$", full, re.M)))
    assert tuple(map(len, counts)) == expected_test_counts and counts[0] <= counts[1]
    rows["rust"] = {"baseline": len(counts[0]), "current": len(counts[1]), "added_tests": sorted(counts[1] - counts[0])}
    assert (root / "areas.log").read_text().splitlines() == hardware["event_area"]
    rows["events"] = hardware["event_area"]
    exits = dict(x.split() for x in (root / "exits.tsv").read_text().splitlines())
    assert len(exits) == 9 and set(exits.values()) == {"0"}
    rows["suite_exit_codes"] = exits
    rows["c_variants_verified"] = len(prior["c_variants"])
    for folder, pattern, phrase, number in [
            ("word-proofs", "**/proof.log", "SUCCESS!", 7),
            ("meter-proofs", "*/proof.log", "VERIFICATION SUCCESSFUL", 6)]:
        logs = sorted((root / folder).glob(pattern))
        assert len(logs) == number and all(phrase in f.read_text() for f in logs), folder
        rows[folder] = [str(f.relative_to(root)) for f in logs]
    for suite, expected, fails in [("practical", 10, set()), ("development", 12, {"5"}),
                                  ("independent", 12, {"3", "6", "7"})]:
        results = {f.parent.name: read(f) for f in (root / suite).glob("*/official.json")}
        assert len(results) == expected
        assert {k for k, v in results.items() if v["status"] != "PASS"} == fails
        assert all(v["samples"] == 512 for v in results.values() if v["status"] == "PASS")
        rows[suite + "_official_samples"] = results
    assert len(list((root / "negative").glob("*/counterexample.json"))) == 8
    return rows


def main():
    p = argparse.ArgumentParser()
    p.add_argument("root", type=Path)
    p.add_argument("refs", type=Path)
    args = p.parse_args()
    root, refs = args.root.resolve(), args.refs.resolve()
    files = set()
    pairs = 0
    for group in ("development", "independent", "independent-baseline", "large-before", "large-after"):
        folder = root / group
        for f in folder.rglob("report.html"):
            doc = f.read_text().rsplit("<summary>Full analysis and evidence</summary><pre>", 1)
            assert len(doc) == 2 and json.loads(html.unescape(doc[1].split("</pre>", 1)[0])) == read(f.with_suffix(".json")), f
            pairs += 1
        for f in folder.rglob("*"):
            if f.is_file() and f.suffix in {".html", ".json", ".bin", ".dis", ".sv", ".v", ".log", ".c", ".pio", ".tsv", ".csv", ".o"}:
                if f.name in {"core.json", "imem.bin", "cut.json", "nets.json"} or "exhaustive" in f.parts:
                    continue
                files.add(f)
    index = {"regressions": regression(root, refs), "firmware": read(root / "firmware/linked.json"),
             "full_support": {n: read(root / ("large-after/exhaustive-support/" + n + "-result.json"))
                              for n in ["nets", "cut"]}, "report_pairs": pairs}
    for row in index["full_support"].values():
        assert row["assignments"] == 65536 and row["counterexamples"] == 0
    for group, patterns in {
        "": ["rc-*.log", "before.log", "areas.log", "release-regression.log", "exits.tsv", "placements.log",
             "large-interleaved.tsv", "publication.log", "cbmc.log", "word-proofs.log"],
        "negative": ["*/*.json", "*/*.v", "*/*.sv", "*/*.c", "*/*.log"],
        "check-mixed": ["exercise.json"], "official-trace": ["retire.csv", "replay.log"],
        "firmware": ["linked.json", "*/linked-*.dis", "*/uf2.log"],
        "eda": ["status", "*-composition/*/result.json", "*/registered-bus-sampled*/joined/result.json",
                "c-official/Os/*/*/joined/result.json", "*/*/clocked_pad_proof.json"],
        "meter-proofs": ["*/*.log", "*/*.c"], "word-proofs": ["**/proof.log"],
        "practical": ["*/official.json"], "multicore": ["results.json"], "scale": ["scale.json"],
        "previous-final": ["holdout.json"], "optimizations": ["results.json"], "fpga": ["*/ulx3s-85/stages.tsv"],
    }.items():
        for pattern in patterns:
            files.update((root / group).glob(pattern))
    package = root / "pico-firmware.zip"
    with zipfile.ZipFile(package, "w", compression=zipfile.ZIP_DEFLATED) as z:
        for folder, row in sorted(index["firmware"].items()):
            for filename, expected in row["sha256"].items():
                f = root / "firmware" / folder / filename
                assert digest(f) == expected
                z.writestr(zipfile.ZipInfo(folder + "/" + filename), f.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(package) as z:
        assert len(z.namelist()) == 32 and z.testzip() is None
    index["firmware_zip_sha256"] = digest(package)
    summary = root / "verified.json"
    summary.write_text(json.dumps(index, indent=2) + "\n")
    files.add(summary)
    archive = refs / "bio2spec-circuits-evidence.tar.xz"
    checkout = Path(__file__).resolve().parents[3]
    with tarfile.open(archive, "w:xz", preset=3) as t:
        for f in sorted(files):
            data = f.read_bytes()
            if f.suffix not in {".bin", ".o"}:
                data = data.replace(str(root).encode(), b"build/spec-circuits")
                data = data.replace(str(checkout).encode(), b".").replace(str(Path.home()).encode() + b"/", b"~/")
            info = tarfile.TarInfo(f.relative_to(root).as_posix())
            info.size = len(data)
            t.addfile(info, io.BytesIO(data))
    print(len(files), "evidence files;", pairs, "matching HTML and JSON reports;", digest(archive), archive.name)


if __name__ == "__main__":
    main()
