"""Check count-only reset and shared-reset variants against the same compound part."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'acceptance'))
from build import build_images
from observe import compare_pads
from reference import stimulus


def expected(samples):
    count = capture = previous = 0
    for value in samples:
        rising = value & ~previous
        count = (count + bool(rising & 1)) % 256 if value & 4 else 0
        if rising & 2:
            capture = count
        yield capture
        previous = value


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ('bio_sim', 'simulator', 'cli', 'out'):
        p.add_argument(arg, type=Path)
    args = p.parse_args()
    out = args.out.resolve()
    pads = stimulus()
    build_images(HERE, args.bio_sim, out, ['capture_register'], pads, lambda _: expected(pads))
    case = out / 'capture_register'
    result = compare_pads(case, args.simulator.resolve(), pads, list(expected(pads)), 8)
    assert result['status'] == 'PASS', result
    examples = HERE.parents[2] / 'examples/counter_capture_8bit'
    for listing, destination, matches in [(case/'program.dis', case/'spec', True),
                                          (examples/'program.dis', out/'shared_reset', False)]:
        subprocess.run([args.cli.resolve(), 'spec', listing, '-o', destination], check=True)
        r = json.loads((destination/'report.json').read_bytes())
        if matches:
            assert r['machine_sha256'] == json.loads((out/'manifest.json').read_bytes())['cases']['capture_register']['sha256']
        selection = r['semiconductor_selection']
        complete = [c for c in selection['specialist_ics'] if c['coverage'] == 'CONDITIONAL_WHOLE']
        comparisons = [v['classification'] for v in selection['functional_substitutions']
                       if v['part'] == 'SN74HC590AN']
        if matches:
            assert any(c['devices'] == {'SN74HC590AN': 1} for c in complete)
            assert 'UNDETERMINED' not in comparisons and 'INCOMPATIBLE' not in comparisons
        else:
            assert 'INCOMPATIBLE' in comparisons
            assert all('SN74HC590AN' not in c['devices'] for c in complete)
    (out/'observed.json').write_text(json.dumps(result, indent=2)+'\n')
    print(result, 'both reset contracts checked')


if __name__ == '__main__':
    main()
