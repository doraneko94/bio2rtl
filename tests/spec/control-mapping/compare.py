"""Measure ordinary selectors on the same machine images with an empty executable path."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'sample-route'))
from summarize import summarize


def fields(row, *names):
    return {name: row[name] for name in names if name in row}


def measure(cli, source, folder, empty):
    env = {'HOME': str(empty), 'LANG': 'C', 'PATH': str(empty)}
    start = time.monotonic()
    with subprocess.Popen([cli, 'spec', source, '-o', folder], env=env,
                          stdout=subprocess.DEVNULL) as proc:
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        if proc.returncode:
            raise subprocess.CalledProcessError(proc.returncode, proc.args)
    elapsed = time.monotonic() - start

    report = json.loads((folder / 'report.json').read_bytes())
    row = summarize(report)
    selection = report['semiconductor_selection']
    row['control_models'] = [
        fields(group['parameters'], 'state_word', 'equation', 'bindings', 'external_ports', 'shift_ports')
        for group in report['architecture']['groups'] if 'actions' in group['parameters']
    ]
    row['whole_packages'] = [
        fields(candidate, 'devices', 'packages', 'method', 'coverage')
        for candidate in selection['specialist_ics'] if candidate['coverage'] == 'CONDITIONAL_WHOLE'
    ]
    row['product_comparisons'] = [
        fields(candidate, 'function', 'part', 'width', 'packages', 'classification', 'conditions')
        for candidate in selection['functional_substitutions']
    ]
    allocation = report['allocation']
    row['search'] = {
        'legacy_allocation_nodes': allocation['search_nodes'],
        'legacy_node_limit': allocation['node_limit'],
        'truncated': allocation['truncated'],
        'transfer_bdd_nodes': report['functions']['evidence']['word_transfer'].get('bit_function_nodes'),
    }
    row['profile'] = {'wall_seconds': round(elapsed, 4), 'peak_rss_kib': usage.ru_maxrss}
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('before', 'after', 'out'):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    out = args.out.resolve()
    empty = out / 'no-tools'
    empty.mkdir(parents=True, exist_ok=True)
    if any(empty.iterdir()):
        parser.error(f'Expected an empty directory for PATH: {empty}')
    suites = {
        'acceptance': HERE.parent / 'acceptance/listings',
        'sample-route': HERE.parent / 'sample-route/listings',
        'frozen': HERE / 'listings',
        'compound': HERE,
        'audit-reserve': HERE / 'audit-reserve/listings',
    }
    table = {}
    for suite, directory in suites.items():
        for path in sorted(directory.glob('*.dis')):
            name = path.stem
            if name in table:
                raise ValueError(f'Duplicate listing name: {name}')
            row = {'cohort': 'reserve' if name.endswith('_reserve') else suite}
            for revision in ('before', 'after'):
                cli = getattr(args, revision).resolve()
                row[revision] = measure(cli, path, out / revision / name, empty)
            assert row['before']['machine_sha256'] == row['after']['machine_sha256']
            table[name] = row
    (out / 'comparison.json').write_text(json.dumps(table, indent=2) + '\n')


if __name__ == '__main__':
    main()
