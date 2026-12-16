"""Regenerate report presentations from existing evidence and the fixed offline replay."""
import argparse
from html.parser import HTMLParser
import json
from pathlib import Path
from shutil import copyfile
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit, unquote
import subprocess
import sys
import tarfile

SPEC = Path(__file__).resolve().parents[1]
sys.path[:0]=[str(SPEC/'circuits'),str(SPEC/'selection'),str(SPEC/'production')]
from publish_mapping import diagrams, package_drawings


def demo_listing(directory):
    assembly = directory / "program.dis"
    matches = [p for p in sorted(directory.glob("*.dis"))
               if p != assembly and p.read_bytes() == assembly.read_bytes()]
    return matches[0] if len(matches) == 1 else assembly


def render(cli, listing, out):
    subprocess.run([cli,'spec',listing,'-o',out],check=True,stdout=subprocess.DEVNULL)


class DocumentLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []
        self.ids = set()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "a" and attrs.get("href"):
            self.links.append(urlsplit(attrs["href"]))


def verify_publication(page):
    html = page.read_text()
    assert (page.parent / "architecture.svg").read_text().strip() in html, page
    report = json.loads(page.with_suffix('.json').read_bytes())
    observation = report.get("hardware_verification")
    assert bool(observation) == ("id='hardware-verification'" in html), page
    assert "physical_test" not in report and "product_qualification" not in report, page
    if observation:
        assert observation["tested_machine_sha256"] in html, page
        assert all(device in html for device in observation["platforms"]), page
        assert (observation["tested_machine_sha256"] == report["machine_sha256"]) == (
            observation["image_relationship"] == "observed_image"), page
    for obsolete in ("Hardware validation:", "Hardware measurement: NOT_TESTED",
                     "Board timing and hardware NOT_TESTED", "No physical test was performed",
                     "NOT_TESTED", "UNVERIFIED"):
        assert obsolete not in html, (page, obsolete)
    doc = DocumentLinks()
    doc.feed(html)
    local = [link for link in doc.links if not link.scheme and not link.netloc]
    for link in local:
        if link.path:
            assert (page.parent / unquote(link.path)).is_file(), (page, link)
        elif link.fragment:
            assert unquote(link.fragment) in doc.ids, (page, link)
    return len(local)


def publish_board_observations(cli):
    # The two older deployment pages retain their own proofs and candidate
    # catalogs. Bind their board records to the original build bytes again.
    with TemporaryDirectory() as directory, tarfile.open(
            "docs/baseline/hackathon-qualification-evidence.tar.xz") as archive:
        root = Path(directory)
        for design in ("divider", "i2c"):
            published = Path("docs/release-candidate") / design
            build = root / design
            for name in ("program.bin", "core.sv", "ulx3s-85/top.bit"):
                dest = build / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(archive.extractfile(f"final/{design}/{name}").read())
            copyfile(published / "report.json", build / "report.json")
            updated = root / (design + "-report")
            subprocess.run([cli, "report-hardware", build, "--record",
                            f"tests/deploy/hardware/{design}.json", "-o", updated],
                           check=True, stdout=subprocess.DEVNULL)
            for name in ("report.html", "report.json"):
                copyfile(updated / name, published / name)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('cli',type=Path)
    ap.add_argument('redraw',type=Path)
    ap.add_argument('fixed',type=Path,help="Output of tests/spec/circuits/architectures.py")
    ap.add_argument("--inventory", type=Path, help="Verify published pages and record the local link counts")
    ap.add_argument("--refresh-mcu", action="store_true", help="Re-run current MCU selection for archived images while preserving their dedicated circuits and proof records")
    args=ap.parse_args()
    if args.refresh_mcu:
        import reassess
        sources = reassess.listings(args.fixed)
    inventory = {}
    cli=args.cli.resolve()
    for filename in subprocess.check_output(['git','ls-files','*report.html'],text=True).splitlines():
        page=Path(filename)
        archive=page.with_suffix('.json')
        r=json.loads(archive.read_bytes())
        if r.get('schema')!='bio2spec-allocation-v2':
            continue
        out=page.parent
        if out.parts[0]=='examples':
            with TemporaryDirectory() as tmp:
                render(cli, demo_listing(out.parent), tmp)
                for f in ("architecture.svg", "report.html", "report.json"):
                    copyfile(Path(tmp)/f, out/f)
        else:
            if args.refresh_mcu:
                reassess.attach(cli,archive,r,sources)
            listing=sorted(out.glob('*.dis'))
            name=str(out.name+'/'+listing[0].name) if listing else out.name+' (archived image)'
            snapshot = archive.read_bytes()
            subprocess.run([args.redraw,archive,name],check=True)
            if args.inventory:
                with TemporaryDirectory() as tmp:
                    replay = Path(tmp)
                    (replay / "report.json").write_bytes(snapshot)
                    for asset in out.iterdir():
                        if asset.is_file() and asset.suffix in (".c", ".h", ".pio", ".sv"):
                            copyfile(asset, replay / asset.name)
                    subprocess.run([args.redraw, replay / "report.json", name], check=True)
                    for f in ("report.html", "report.json", "architecture.svg"):
                        assert (replay / f).read_bytes() == (out / f).read_bytes(), (out, f)

        if args.inventory:
            inventory[str(page)] = {"local_links_checked": verify_publication(page)}
            if out.parts[0] != "examples":
                inventory[str(page)]["independent_snapshot_replay"] = "IDENTICAL"
            if out.parts[0] == "examples":
                with TemporaryDirectory() as tmp:
                    render(cli, demo_listing(out.parent), tmp)
                    for f in ("report.html", "report.json", "architecture.svg"):
                        assert (Path(tmp) / f).read_bytes() == (out / f).read_bytes(), (out, f)
                inventory[str(page)]["independent_cli_replay"] = "IDENTICAL"
        if (out/'functional.svg').exists():
            html=page.read_text()
            (out/'functional.svg').write_text(diagrams(html))
            for part,svg in package_drawings(html,r).items():
                target=out/(part+'.svg')
                if target.is_file():
                    target.write_text(svg)
    for directory in ['architecture','functional-mapping']:
        for target in (Path('docs/chip-selection')/directory).glob('*.svg'):
            case=target.stem
            if case.startswith(('development-','independent-','held-out-')):
                cohort,number=case.rsplit('-',1)
                case=cohort+'/'+number
            copyfile(args.fixed/case/'architecture.svg',target)
    # These publications contain an excerpt or timing evidence alongside the drawing.
    root=Path('docs/semiconductor-selection/filter')
    copyfile(args.fixed/'filter/architecture.svg',root/'architecture.svg')
    from publish import write_filter_excerpt
    write_filter_excerpt((args.fixed/'filter/report.html').read_text(),root)
    with TemporaryDirectory() as tmp:
        render(cli,'tests/timing/multiple_gpio/listings/open_reply.dis',tmp)
        copyfile(Path(tmp)/'architecture.svg','docs/io-timing/multiple-gpio/open_reply/architecture.svg')

    publish_board_observations(cli)

    if args.inventory:
        args.inventory.write_text(json.dumps(inventory, indent=2, sort_keys=True) + "\n")


if __name__=='__main__':
    main()
