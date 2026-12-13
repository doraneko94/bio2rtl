"""Check rendered ports and schematic against the serialized views."""
from collections import Counter
from html import unescape
from html.parser import HTMLParser
from pathlib import Path
import json
import xml.etree.ElementTree as ET


class Instances(HTMLParser):
    def __init__(self):
        super().__init__()
        self.instances = []
        self.nodes = set()

    def handle_starttag(self, tag, attrs):
        row = dict(attrs)
        if tag == "tr" and "data-instance" in row:
            self.instances.append(row["data-instance"])
        if tag == "g" and "data-node" in row:
            self.nodes.add(row["data-node"])


def word_port_contract(graph, circuits):
    """Check serialized source ports and effective operand bus widths against the shared BIO cuts."""
    operands = Counter()
    for wire in graph["connections"]:
        src, dst = wire["from"], wire["to"]
        if src.startswith("n"):
            assert wire["output"] == "value"
        elif src.startswith("w"):
            assert wire["output"] == "Q"
        else:
            assert wire["output"] == {"start":"seed","Quantum":"tick","retired_read":"tick","gpio_in":"pins"}[src]
        if src.startswith("n") and dst.startswith("n"):
            operands[dst, src, wire["width"]] += 1
    expected = Counter()
    for idx, net in circuits["nets"].items():
        assert len(net["inputs"]) == len(net["operand_widths"])
        for source, width in zip(net["inputs"], net["operand_widths"]):
            expected["n"+idx, "n"+str(source), max(width, 1)] += 1
    assert operands == expected


def check(folder):
    data = json.loads((folder / "report.json").read_bytes())
    page = (folder / "report.html").read_text()
    if "architecture" not in data:
        # Older frozen reports embedded the entire JSON document as escaped text.
        marker="<summary>Full analysis and evidence</summary><pre>"
        parts=page.rsplit(marker,1)
        assert len(parts)==2 and json.loads(unescape(parts[1].split("</pre>",1)[0]))==data
        return data
    arch = data["architecture"]
    if arch.get("logic"):
        f = data["functions"]
        word_port_contract(arch["logic"], f.get("circuits") or f["evidence"]["retired_read_circuits"])
    expected = []
    for key in ("overview", "functional_blocks", "logic", "block_groups"):
        v = arch.get(key) or {"nodes": {}, "connections": []}
        expected += sorted(v["nodes"])
        for e in v["connections"]:
            assert e["from"] in v["nodes"] and e["to"] in v["nodes"]
            assert e["input"] and e["output"] and e["width"] > 0
    parser = Instances()
    parser.feed(page)
    assert sorted(expected) == sorted(parser.instances)
    svg = (folder / "architecture.svg").read_text()
    nodes = {e.attrib["data-node"] for e in ET.fromstring(svg).iter() if "data-node" in e.attrib}
    assert nodes <= parser.nodes
    if "default_view" in arch:
        view = (data["functions"].get("evidence") or {}).get("connected_stages") or arch[arch["default_view"]]
        assert svg.strip() in page, "Embedded schematic differs from standalone artifact"
        signals = [el for el in ET.fromstring(svg).iter() if el.attrib.get("class") == "signal"]
        actual = set()
        for el in signals:
            actual.update(d.text for d in el.findall("{*}desc") or [el.find("{*}title")])
        expected = {f"{e['from']}.{e['output']} → {e['to']}.{e['input']} · {e['width']} bits · {e['role']}"
                    for e in view["connections"]}
        assert actual == expected, (expected - actual, actual - expected)
    alloc = data["allocation"]
    if "placements" in data:
        indices = [i["configuration"] for key in ("discrete", "microcontrollers") for i in data["placements"][key]]
        assert sorted(indices) == list(range(len(alloc["configurations"])))
    return data
