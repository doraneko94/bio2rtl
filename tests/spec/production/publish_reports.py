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
            if path.suffix not in (".pio", ".sv", ".c") or path.is_absolute() or ".." in path.parts:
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
    copyfile(listing, destination / listing.name)
    project = listing.with_name("bio2rtl.toml")
    if project.exists():
        copyfile(project, destination / project.name)
    allocation = data["allocation"]
    selection = allocation["frequency_selection"]
    choices = allocation["prototype_choices"]
    lines = [
        f"# {folder.name} selection results", "",
        f"[Input]({listing.name}) · [Full HTML](report.html) · [Machine-readable results](report.json)", "",
        "The table uses the exact allocations and order quantities in the linked evaluation. "
        "The sample ceiling is conditional on the timing model; board qualification is " + data["physical_test"] + ".", "",
        "| Implementation | Parts | Modeled ceiling (samples/s) | Complete BOM (100 of each SKU) |",
        "|---|---|---:|---:|",
    ]
    for row in choices:
        quote = row["prices"]["production_bom"]
        cost = f'{quote["currency"]} {quote["component_subtotal_micros"] / 1_000_000:.5f}' if quote else "Unquoted"
        rate = row["modeled_sample_ceiling_hz"]
        lines.append(f'| {row["method"]} | {devices(row)} | {rate if rate is not None else "Unevaluated"} | {cost} |')
    lines += ["", "## Purchase-price screening by requested sample rate", "",
              "Each price leader still requires an exact setting on its clock grid. See the full report for alternatives, pin timing and incomplete quotes.", "",
              "| Requested samples/s | Lowest complete BOM in each comparable basket |", "|---|---|"]
    for band in selection["bands"]:
        groups = band["objectives"]["cheapest_complete_bom"]
        leaders = [" / ".join(devices(choices[i]) for i in g["choices"]) for g in groups]
        lines.append(f'| {band["sample_hz_min"]}–{band["sample_hz_max"] or "above"} | {"; ".join(leaders) or "None priced and eligible"} |')
    (destination / "README.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ["reports", "inputs", "destination"]:
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    for case, listing in {
        "pwm": "practical/variable_duty/program.dis", "meter": "meter-input/meter.dis",
        "hold6": "independent/1/program.dis", "parallel": "variants/parallel.dis",
    }.items():
        export(args.reports / case, args.destination / case, args.inputs / listing)
