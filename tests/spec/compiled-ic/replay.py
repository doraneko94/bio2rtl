"""Replay the compiled circuit listings with only Python and the offline Rust CLI."""
import argparse
import hashlib
import json
from pathlib import Path
from zipfile import ZipFile

from cohort import HERE, cases
from evaluate import ROOT, assess, listing_image, measure


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('cli', type=Path)
    parser.add_argument('output', type=Path, help='new output directory for listings and reports')
    args = parser.parse_args()
    cli = args.cli.resolve()
    args.output.mkdir(parents=True, exist_ok=False)
    scores = json.loads((ROOT/'docs/compiled-ic/results.json').read_bytes())
    images = {r['id']: r['sha256'] for r in scores['cases']}
    fixtures = list(cases())
    assert set(images) == {case.name for case in fixtures}
    with ZipFile(HERE/'listings.zip') as archive:
        assert sorted(archive.namelist()) == sorted(c.name+'.dis' for c in fixtures)
        for case in fixtures:
            listing = args.output/(case.name+'.dis')
            listing.write_bytes(archive.read(listing.name))
            assert hashlib.sha256(listing_image(listing)).hexdigest() == images[case.name], case.name
            transfer, solutions = measure(cli, listing, args.output/case.name)
            assert assess(case, transfer, solutions), case.name
    print(f'{len(fixtures)} compiled listings matched their function, GPIO and package expectations')


if __name__ == '__main__':
    main()
