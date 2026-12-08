"""Verify independently rebuilt release deployments (no simulator or compiler input)."""
import hashlib
import json
import sys
from html.parser import HTMLParser
from pathlib import Path


class ReportData(HTMLParser):
    def __init__(self):
        super().__init__()
        self.collect = False
        self.chunks = []

    def handle_starttag(self, tag, attrs):
        assert tag not in {"iframe", "script", "link", "img"}
        if tag == "pre":
            self.collect = True

    def handle_endtag(self, tag):
        if tag == "pre":
            self.collect = False

    def handle_data(self, data):
        if self.collect:
            self.chunks.append(data)


def read_report(directory):
    with (directory / "report.json").open() as stream:
        report = json.load(stream)
    parser = ReportData()
    parser.feed((directory / "report.html").read_text())
    assert json.loads("".join(parser.chunks)) == report
    return report


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(deployment, name, baseline):
    design = deployment / name
    report = read_report(deployment / (name + "-report"))
    raw = read_report(design)
    assert raw["physical_board_test"] == "NOT_TESTED"
    board, = report["boards"]
    assert board["board"] == "ulx3s-85"
    for stage in ("simulation", "synthesis", "place_route", "timing", "bitstream"):
        assert board[stage] == "PASS", (name, stage)
    assert sha(design / "ulx3s-85/top.bit") == board["bitstream_sha256"] == baseline["bitstream_sha256"]
    assert sha(design / "core.sv") == board["functional_rtl"]["sha256"] == baseline["portable_rtl"]["sha256"]
    assert sha(design / "program.bin") == report["firmware_sha256"] == baseline["firmware_sha256"]
    assert report["archived_official"] == baseline["archived_official"]
    assert report["portable_event_equivalence"]["status"] == baseline["portable_proof"]
    assert report["specification"]["tr1um"]["value"] == baseline["tr1um"]
    assert board["synthesis_cells_by_type"] == baseline["resources_ecp5"]
    assert board["routed_timing"] == baseline["routes"]
    assert board["hardware"] == "NOT_TESTED"
    assert board["hardware_observation"]["record"]["result"] == ("PASS" if name == "divider" else "NOT_TESTED")
    assert len(report["candidates"]) == 11
    return report


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[2]
    baseline = json.loads((root / "docs/baseline/hackathon-qualification.json").read_text())
    if len(sys.argv) < 2:
        sys.exit("usage: verify_reproduction.py ULX_DEPLOYMENT_DIR [REPEATED_DIR ...]")
    for name in ("divider", "i2c"):
        reports = [verify(Path(path), name, baseline["deploy"][name]) for path in sys.argv[1:]]
        for report in reports[1:]:
            assert report == reports[0], f"{name}: independently produced final report differs"
        print(f"{name}: verified {len(reports)} deployment(s), artifact hashes, core/with-support cells and area, resources, route, proof, simulation and embedded JSON")
