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
        self.device_tables = []
        self.summary_rows = []
        self.in_summary = False
        self.in_candidate = False
        self.row = None
        self.language = None
        self.contract_summary = []
        self.in_contract = False

    def handle_starttag(self, tag, attrs):
        assert tag not in {"iframe", "script", "link", "img"}
        if tag == "html":
            self.language = dict(attrs).get("lang")
        if tag == "details" and dict(attrs).get("class") == "contract":
            self.in_contract = True
        if tag == "table" and dict(attrs).get("id") == "candidates":
            self.in_summary = True
        if tag == "pre":
            self.collect = True
        elif tag == "li":
            self.in_candidate = True
            self.device_tables.append([])
        elif (self.in_candidate or self.in_summary) and tag == "tr":
            self.row = []
            (self.summary_rows if self.in_summary else self.device_tables[-1]).append(self.row)
        elif self.row is not None and tag in {"th", "td"}:
            self.row.append("")

    def handle_endtag(self, tag):
        if tag == "summary":
            self.in_contract = False
        if tag == "table":
            self.in_summary = False
        if tag == "pre":
            self.collect = False
        elif tag == "li":
            self.in_candidate = False
        elif tag == "tr":
            self.row = None

    def handle_data(self, data):
        if self.in_contract:
            self.contract_summary.append(data)
        if self.collect:
            self.chunks.append(data)
        elif self.row:
            self.row[-1] += data


def displayed(value, unit):
    if value is None:
        value = "Unknown"
    elif not isinstance(value, str):
        value = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
    return f"{value} {unit}".rstrip()


def read_report(directory):
    source = (directory / "report.json").read_text()
    report = json.loads(source)
    parser = ReportData()
    page = (directory / "report.html").read_text()
    parser.feed(page)
    assert parser.language == "en"
    product = report["product_requirements"]["value"]
    assert "function" not in product and "properties" not in product
    observed = report["specification"]["observed_behavior"]
    summary = "Observed BIO behavior: " + (observed["family"] or "Uncharacterized")
    if product["io_mv"] is not None:
        summary += f" · I/O rail: {product['io_mv'] / 1000:g} V"
    assert "".join(parser.contract_summary) == summary
    proof = report["portable_event_equivalence"]["status"]
    assert f"<dt>Independent RTL waveform check</dt><dd>{proof}</dd>" in page
    assert json.loads("".join(parser.chunks)) == report
    # Compare the visible decimal digits as emitted by the CLI without re-rounding through float.
    published = json.loads(source, parse_float=str)
    for candidate, table in zip(published["candidates"], parser.device_tables, strict=True):
        expected = [["Criterion", "Required or used", "Rule", "Candidate value", "Result"]]
        for check in candidate["comparisons"]:
            unit = check["unit"]
            if unit == "sites" and check["required_or_used"] == 0:
                continue
            expected.append([check["metric"], displayed(check["required_or_used"], unit),
                             check["rule"], displayed(check["capability"], unit), check["result"]])
        assert [[cell.strip() for cell in row] for row in table] == expected, candidate["part"]
    # Check the primary table as a reader sees it, including both sides of the pin comparison.
    header, *rows = parser.summary_rows
    parts = {c["part"]: c for c in report["candidates"]}
    assert sorted(r[0] for r in rows) == sorted(parts)
    assert str(report["product_requirements"]["minimum_signal_pins_including_requested_reserve"]) + " pins" in header[2]
    assert all("supply" not in h.lower() and "voltage" not in h.lower() for h in header)
    verdicts = {"QUALIFIED":"Qualified", "CANDIDATE":"Candidate", "NEEDS_DATA":"Needs data", "EXCLUDED":"Excluded"}
    for part, verdict, pins, *rest in rows:
        candidate = parts[part]
        assert verdict == verdicts[candidate["screening"]]
        check = next(c for c in candidate["comparisons"] if c["metric"] == "Signal pins")
        mark = {"WITHIN_LIMIT":"Fits", "CONFLICT":"Conflict", "UNKNOWN":"Unknown"}[check["result"]]
        amount = check["capability"] if check["capability"] is not None else "Unknown"
        assert pins == f"{mark} {amount}", (part, pins, check)
        assert rest[-1].strip()
    return report


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(deployment, name, baseline):
    design = deployment / name
    report = read_report(deployment / (name + "-report"))
    raw = read_report(design)
    assert "physical_board_test" not in raw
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
    assert "hardware" not in board
    if name == "divider":
        assert board["hardware_observation"]["record"]["result"] == "PASS"
    else:
        assert "hardware_observation" not in board
    assert len(report["candidates"]) == 11
    by_part = {c["part"]: c for c in report["candidates"]}
    def metrics(part):
        return {c["metric"]: c for c in by_part[part]["comparisons"]}
    design_pins = sum(report["specification"][k] for k in ("input_count", "output_count", "bidirectional_count"))
    pins = metrics("ATtiny402")["Signal pins"]
    assert (pins["required_or_used"], pins["capability"], pins["result"]) == (design_pins + 1, 6, "WITHIN_LIMIT")
    rp = metrics("RP2350A")
    assert rp["Signal pins"]["required_or_used"] == design_pins + 1
    assert rp["Signal pins"]["capability"] == 30
    assert rp["Target implementation"]["result"] == "UNKNOWN"
    assert by_part["RP2350A"]["screening"] == "NEEDS_DATA"
    routed = metrics(board["target"])
    for resource, counts in board["route_report"]["utilization"].items():
        row = routed[resource]
        assert (row["required_or_used"], row["capability"], row["result"]) == (counts["used"], counts["available"], "WITHIN_LIMIT")
    for domain, timing in board["routed_timing"]["clock_domains_mhz"].items():
        row = routed["Internal clock " + domain]
        assert (row["required_or_used"], row["capability"]) == (timing["constraint"], timing["achieved"])
    cells = metrics("TR-1um")["Mapped core cells"]
    assert cells["required_or_used"] == report["specification"]["tr1um"]["value"]["core"]["count"]
    assert cells["result"] == "USAGE_ONLY"
    if name == "i2c":
        bus = report["specification"]["observed_behavior"]
        assert bus["write_ack"] == bus["read_ack"] == [0x42]
        address = metrics("TCA9534")["address_7bit"]
        assert (address["required_or_used"],address["capability"],address["result"]) == (66,list(range(32,40)),"CONFLICT")
        assert metrics("TCA9534")["Bus rate"]["result"] == "WITHIN_LIMIT"
        assert by_part["TCA9534"]["status"] == "INCOMPATIBLE"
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
