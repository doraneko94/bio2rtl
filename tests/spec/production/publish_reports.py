"""Export text-only selection reports from local qualification runs."""
import argparse
import json
from html.parser import HTMLParser
from pathlib import Path
from shutil import copyfile


class ModelLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.files = set()

    def handle_starttag(self, tag, attrs):
        href = dict(attrs).get("href", "")
        if tag == "a" and href and not href.startswith(("https://", "http://", "#")):
            path = Path(href)
            if path.suffix not in (".pio", ".sv", ".c", ".svg") or path.is_absolute() or ".." in path.parts:
                raise ValueError(f"Unexpected report attachment {href}")
            self.files.add(path)


def devices(row):
    return ", ".join(f"{part} ×{count}" for part, count in row["devices"].items())


def export(folder, destination, listing):
    destination.mkdir(parents=True, exist_ok=True)
    data = json.loads((folder / "report.json").read_bytes())
    links = ModelLinks()
    links.feed((folder / "report.html").read_text())
    for name in {*links.files, Path("report.html"), Path("report.json")}:
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        copyfile(folder / name, target)
    if listing.resolve() != (destination/listing.name).resolve():
        copyfile(listing, destination / listing.name)
    project = listing.with_name("bio2rtl.toml")
    if project.exists() and project.resolve() != (destination/project.name).resolve():
        copyfile(project, destination / project.name)
    allocation = data["allocation"]
    choices = {row["configuration_index"]: row for row in allocation["prototype_choices"]}
    architecture = data["architecture"]
    features=data["functions"]["features"]
    lines = [f"# {folder.name} functional architecture", "",
             f"[Executable input]({listing.name}) · [HTML report](report.html) · [JSON](report.json)", "",
             "![Functional circuit](architecture.svg)", "",
             "| Instance | Circuit | Width | Edge |", "|---|---|---:|---|"]
    for key,f in features.items():
        lines.append(f"| {key} | {f['kind']} | {f['width'] or 'open'} | {f['edge']} |")
    if not features:
        for key,block in (architecture["functional_blocks"] or {}).get("nodes",{}).items():
            if key.startswith("w") or block["kind"] in ("edge detector","comparator"):
                lines.append(f"| {key} | {block['kind']} | {block['width']} | {block['spec'].get('capture',{}).get('edge','sample')} |")
    lines += ["", "| Placement | Parts | Modeled samples/s | Scope |", "|---|---|---:|---|"]
    for placement in data["placements"]["discrete"] + data["placements"]["microcontrollers"]:
        row = choices.get(placement["configuration"])
        if row is None:
            continue
        rate = row["modeled_sample_ceiling_hz"]
        lines.append(f'| {row["method"]} | {devices(row)} | {rate if rate is not None else "open"} | {row["selection_basis"]} |')
    lines += ["", "The report includes operating bands, exact timer settings, unassigned behavior and physical connections. "
              "Physical test status: "+data["physical_test"]+"."]
    (destination / "README.md").write_text("\n".join(lines) + "\n")


def functional_examples(run, destination):
    """Publish bounded-size diagrams plus the machine-readable case inventory."""
    cases = json.loads((run / "summary.json").read_bytes())
    dest = destination/"architecture"
    dest.mkdir(parents=True, exist_ok=True)
    lines = ["# Functional decomposition and replay", "",
             "The diagram column counts nodes and directed signals at the displayed level. The logic column counts nodes in the sampled port graph. "
             "The initialized check covers retained words and pad publication where a sampled miter exists.", "",
             "| Input | Diagram (nodes / signals) | Sampled logic nodes | Sampled connections | Initialized graph |",
             "|---|---|---:|---:|---|"]
    for title,key in [("Event divider","divider4"),("Three independent functions","parallel"),
                      ("Six-bit capture","independent/1"),("Live duty setting","pwm"),
                      ("Pulse width","meter"),("Serial receiver","development/8"),("Save and clear","window"),
                      ("Complementary PWM","complementary"),("Interlock","development/7"),
                      ("I²C GPIO target","i2c"),("Nonlinear filter","filter")]:
        item=cases[key]
        if key in ("pwm","meter","parallel","independent/1"):
            name="hold6" if key=="independent/1" else key
            link=f"../{name}/architecture.svg"
        else:
            link=key.replace("/","-")+".svg"
            copyfile(run/key/"architecture.svg", dest/link)
        arch = json.loads((run/key/"report.json").read_bytes())["architecture"]
        view = arch[arch["default_view"]]
        lines.append(f"| {title} | [Circuit]({link}) ({len(view['nodes'])} / {len(view['connections'])}) | {item['logic_nodes']} | {item['logic_connections']} | {item['initialized_graph_check']} |")
    (dest/"summary.json").write_text(json.dumps(cases,indent=2,sort_keys=True)+"\n")
    lines += ["", "An event divider and the I²C probe have separate event-model evidence. "
              "The nonlinear filter has a dependency graph and a timed-out whole-transfer proof. "
              "A partial read-to-read graph does not establish a once-per-Quantum execution schedule.",
              "", "[All 36 frozen inputs and eight focused replays](summary.json) · [Physical placements and full reports](../README.md)",
              "", "From the repository root, reproduce the inventory with:",
              "", "```sh", 'python3 tests/spec/circuits/architectures.py target/release/bio2rtl build/architecture-replay --prove-with "$(command -v yosys)"', "```"]
    (dest/"README.md").write_text("\n".join(lines)+"\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ["reports", "inputs", "destination"]:
        parser.add_argument(arg, type=Path)
    parser.add_argument("--architectures",type=Path,help="Completed ordinary-CLI and SAT replay")
    args = parser.parse_args()
    if args.architectures:
        functional_examples(args.architectures,args.destination)
    for case, listing in {
        "pwm": "practical/variable_duty/program.dis", "meter": "meter-input/meter.dis",
        "hold6": "independent/1/program.dis", "parallel": "variants/parallel.dis",
    }.items():
        export(args.reports / case, args.destination / case, args.inputs / listing)
