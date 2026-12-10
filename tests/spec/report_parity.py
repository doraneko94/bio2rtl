"""Check rendered ports and schematic against the serialized views."""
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


def check(folder):
    data = json.loads((folder / "report.json").read_bytes())
    arch = data["architecture"]
    expected = []
    for key in ("overview", "functional_blocks", "logic", "block_groups"):
        v = arch.get(key) or {"nodes": {}, "connections": []}
        expected += sorted(v["nodes"])
        for e in v["connections"]:
            assert e["from"] in v["nodes"] and e["to"] in v["nodes"]
            assert e["input"] and e["output"] and e["width"] > 0
    parser = Instances()
    page = (folder / "report.html").read_text()
    parser.feed(page)
    assert sorted(expected) == sorted(parser.instances)
    svg = (folder / "architecture.svg").read_text()
    nodes = {e.attrib["data-node"] for e in ET.fromstring(svg).iter() if "data-node" in e.attrib}
    assert nodes <= parser.nodes
    alloc = data["allocation"]
    if "placements" in data:
        indices = [i["configuration"] for key in ("discrete", "microcontrollers") for i in data["placements"][key]]
        assert sorted(indices) == list(range(len(alloc["configurations"])))
    return data
