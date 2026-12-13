"""Replay the old cohorts and the precommitted timing corpus with an empty PATH."""
import argparse
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'control-mapping'))
from compare import measure

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('cli', type=Path)
p.add_argument('out', type=Path)
a = p.parse_args()
root = a.out.resolve()
empty = root / 'empty-path'
empty.mkdir(parents=True, exist_ok=True)
assert not any(empty.iterdir())
previous = json.loads((HERE.parents[2] / 'docs/control-mapping/comparison.json').read_bytes())
rows = {}
for directory in ['acceptance/listings', 'sample-route/listings', 'control-mapping/listings',
                  'control-mapping/audit-reserve/listings', 'control-mapping', 'io-time/listings']:
    for source in sorted((HERE.parent / directory).glob('*.dis')):
        name = source.stem
        row = measure(a.cli.resolve(), source, root / name, empty)
        comp = previous.get(name)
        if comp:
            assert comp['after']['machine_sha256'] == row['machine_sha256']
        report = json.loads((root / name / 'report.json').read_bytes())
        ev = report['functions']['evidence']
        rows[name] = dict(cohort=comp['cohort'] if comp else 'timing-frozen',
                          image_sha256=row['machine_sha256'], mcu=row['mcu'],
                          before=comp['after']['whole_packages'] if comp else None,
                          after=row['whole_packages'], profile=row['profile'],
                          retired_io_events=len((ev.get('io_sequence') or {}).get('events', [])),
                          search=row['search'])
(root / 'comparison.json').write_text(json.dumps(rows, indent=2) + '\n')
