"""Check that incorrect numbered connections have reachable pin-level counterexamples."""
import argparse
import json
from pathlib import Path
import re

from cohort import cases, observations
from verify import package_trace


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('reports', type=Path)
    parser.add_argument('out', type=Path)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    tests = [
        ('high-stage-carry', 'serial_clamp', 'CD74HC283E', 1, {12:'GND'}),
        ('broken-cascade', 'serial_clamp', 'CD74HC283E', 1, {7:'GND'}),
        ('transparent-setting', 'serial_clamp', 'SN74HC595N', 0, 'shift'),
        ('wrong-serial-alignment', 'mailbox', 'SN74HC165N', 0, {6:'GND'}),
    ]
    results = {}
    for label, family, part, which, changes in tests:
        case = next(c for c in cases() if c.family==family and c.width==5 and c.fault=='-')
        report = json.loads((args.reports/case.name/'spec/report.json').read_bytes())
        [row] = [s for s in report['semiconductor_selection']['specialist_ics']
                 if s['coverage']=='CONDITIONAL_WHOLE']
        design = report['allocation']['configurations'][row['configuration_index']]
        index = [i for i, d in enumerate(design['assignments']) if d['device']==part][which]
        if changes == 'shift':
            changes = {12: design['assignments'][index]['pins']['11']}
        path = args.out/label
        path.mkdir()
        try:
            package_trace(case, design, path, *observations(case), mutation=(index,changes))
        except ValueError as exc:
            match = re.search(r'FATAL: fixture.sv:\d+: (sample\s+\d+ got \w+ expected \w+)',str(exc))
            if not match:
                raise
            results[label] = dict(image=case.name, package=index+1, pins=changes,
                                  witness=' '.join(match[1].split()))
        else:
            raise AssertionError(f'{label}: undetected wiring change')
    (args.out/'results.json').write_text(json.dumps(results,indent=2)+'\n')


if __name__ == '__main__':
    main()
