"""Replay read-only hardware imports against the previously qualified deployment."""
import copy
import hashlib
import json
from html.parser import HTMLParser
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

root = Path(__file__).resolve().parents[3]
cli = Path(sys.argv[1]).resolve()
class Embedded(HTMLParser):
    def __init__(self):
        super().__init__()
        self.inside = False
        self.data = []
    def handle_starttag(self, tag, attrs):
        if tag == "pre":
            self.inside = True
        assert tag not in {"iframe", "script", "link"}
    def handle_endtag(self, tag):
        if tag == "pre":
            self.inside = False
    def handle_data(self, data):
        if self.inside:
            self.data.append(data)

with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    if len(sys.argv) == 3:
        for design in ["divider", "i2c"]:
            for filename in ["core.sv", "program.bin", "report.json", "ulx3s-85/top.bit"]:
                dest = tmp / design / filename
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(Path(sys.argv[2]) / design / filename, dest)
    else:
        with tarfile.open(root / "docs/baseline/hackathon-qualification-evidence.tar.xz") as archive:
            for design in ["divider", "i2c"]:
                dep = tmp / design
                for filename in ["core.sv", "program.bin", "report.json", "ulx3s-85/top.bit"]:
                    dest = dep / filename
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(archive.extractfile(f"final/{design}/{filename}").read())
    def run(label, design, record, *, reject=False, duplicate=False):
        dest = tmp / label
        path = tmp / "record.json"
        path.write_text(json.dumps(record))
        args = [cli, "report-hardware", tmp / design, "--record", path, "-o", dest]
        if duplicate:
            args += ["--record", path]
        result = subprocess.run(args, capture_output=True)
        if reject:
            assert result.returncode != 0 and not dest.exists(), label
            return
        assert result.returncode == 0, result.stderr
        report = json.loads((dest / "report.json").read_text())
        parser = Embedded()
        parser.feed((dest / "report.html").read_text())
        assert json.loads("".join(parser.data)) == report
        return report

    records = {name: json.loads((root / f"tests/deploy/hardware/{name}.json").read_text()) for name in ["divider", "i2c"]}
    for design, rec in records.items():
        r = run(f"{design}-updated", design, rec)
        board = next(b for b in r["boards"] if b["board"] == "ulx3s-85")
        assert "hardware" not in board
        if rec["result"] == "NOT_TESTED":
            assert "hardware_observation" not in board and "physical_board_test" not in r
        else:
            assert board["hardware_observation"]["record"]["result"] == rec["result"]
            assert r["physical_board_test"] == "REPORTED_FUNCTION_ONLY"
        original = json.loads((tmp / design / "report.json").read_text())
        for k in ["portable_event_equivalence", "archived_official", "tr1um_equivalence", "specification"]:
            assert r[k] == original[k]
        assert "function" not in r["product_requirements"]["value"]
        assert "properties" not in r["product_requirements"]["value"]
        if "observed_behavior" not in original["specification"]:
            for chip in r["candidates"]:
                if chip["class"] == "fixed-function":
                    assert not any(row["metric"] in ("Observed interface", "divide_by", "address_7bit") for row in chip["comparisons"])
                    assert chip["screening"] != "CANDIDATE"
        assert all("hardware_observation" not in b for b in r["boards"] if b["board"] != "ulx3s-85")
    rec = records["divider"]
    assert run("duplicate-result", "divider", rec, reject=True, duplicate=True) is None
    run("wrong-program", "i2c", rec, reject=True)
    for key in ["firmware_sha256", "config_sha256", "rtl_sha256", "bitstream_sha256"]:
        wrong = copy.deepcopy(rec)
        wrong["reference"][key] = "0"*64
        run("bad-"+key, "divider", wrong, reject=True)
    for key, val in [("project","different"),("board","arty-a7-100"),("reference_target","other"),("flashed_bitstream_sha256","f"*64),("observed_fpga_part","other"),("result","UNKNOWN")]:
        run("bad-"+key, "divider", dict(rec, **{key:val}), reject=True)
    run("bad-duty", "divider", dict(rec, measurements=dict(rec["measurements"], duty_percent=101)), reject=True)
    run("unperformed-measurement", "i2c", dict(records["i2c"], measurements=dict(rec["measurements"],input_hz=2)), reject=True)
    run("conflicting-pass", "divider", dict(rec, checks=dict(rec["checks"],reset="FAIL")), reject=True)
    measured = run("numeric", "divider", dict(rec, measurements=dict(rec["measurements"], input_hz=1.875)))
    sample, = measured["specification"]["evidence_types"]["physical_measurement"]
    assert sample["values"] == {"input_hz": 1.875} and sample["scope"] == "REPORTED_FUNCTION_ONLY"
    assert measured["boards"][0]["pad_timing"]["maximum_communication_hz"] is None
    bit = tmp / "divider/ulx3s-85/top.bit"
    digest = hashlib.sha256(bit.read_bytes()).hexdigest()
    bound = run("bound", "divider", dict(rec, flashed_bitstream_sha256=digest))
    assert bound["boards"][0]["hardware"] == "PASS"
    part = next(c for c in bound["candidates"] if c["part"]==rec["reference_target"])
    assert part["implementation_stage"]=="HARDWARE_TESTED" and part["status"]=="CONDITIONAL"
    failed = run("failed", "divider", dict(rec, flashed_bitstream_sha256=digest,result="FAIL"))
    assert failed["boards"][0]["hardware"] == "FAIL"
    assert next(c for c in failed["candidates"] if c["part"]==rec["reference_target"])["status"]=="UNDETERMINED"
    for name in ["program.bin","core.sv","ulx3s-85/top.bit"]:
        f = tmp / "divider" / name
        data = f.read_bytes()
        f.write_bytes(data+b'!')
        run("changed-"+f.name,"divider",rec,reject=True)
        f.write_bytes(data)
    print("PASS: report-only imports, identity checks, functional and hash-bound results, separate boards, JSON/HTML equality")
