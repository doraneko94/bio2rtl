"""Regenerate report presentations from existing evidence and the fixed offline replay."""
import argparse
import json
from pathlib import Path
from shutil import copyfile
import subprocess
import sys

SPEC = Path(__file__).resolve().parents[1]
sys.path[:0]=[str(SPEC/'circuits'),str(SPEC/'selection'),str(SPEC/'production')]
from publish_mapping import diagrams, package_drawings


def render(cli, listing, out):
    subprocess.run([cli,'spec',listing,'-o',out],check=True,stdout=subprocess.DEVNULL)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('cli',type=Path)
    ap.add_argument('redraw',type=Path)
    ap.add_argument('fixed',type=Path,help="Output of tests/spec/circuits/architectures.py")
    args=ap.parse_args()
    cli=args.cli.resolve()
    for filename in subprocess.check_output(['git','ls-files','*report.html'],text=True).splitlines():
        page=Path(filename)
        archive=page.with_suffix('.json')
        r=json.loads(archive.read_bytes())
        if r.get('schema')!='bio2spec-allocation-v2':
            continue
        out=page.parent
        if out.parts[0]=='examples':
            render(cli,out.parent/'program.dis',out)
        else:
            listing=sorted(out.glob('*.dis'))
            name=str(out.name+'/'+listing[0].name) if listing else out.name+' (archived image)'
            subprocess.run([args.redraw,archive,name],check=True)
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
    work=args.fixed.parent/'open_reply'
    render(cli,'tests/timing/multiple_gpio/listings/open_reply.dis',work)
    copyfile(work/'architecture.svg','docs/io-timing/multiple-gpio/open_reply/architecture.svg')


if __name__=='__main__':
    main()
