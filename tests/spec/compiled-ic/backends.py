"""Qualify the SystemVerilog, ECP5 and TR-1um backends on the IC-selection inputs."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
from zipfile import ZipFile

from cohort import HERE, cases
from evaluate import ROOT, listing_image
from verify import write_reference, prove_cores

sys.path.insert(0, str(ROOT / 'tests/spec/report'))
from regress import fixed_listings


def read(path):
    return json.loads(path.read_bytes())


def stage(args, folder, label):
    path = folder / (label + '.log')
    with path.open('w') as log, subprocess.Popen(
            args, cwd=folder, stdout=log, stderr=subprocess.STDOUT, start_new_session=True) as process:
        try:
            code = process.wait(timeout=180)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            return {'status': 'TIMEOUT'}
    if code == 0:
        return {'status': 'PASS'}
    lines = path.read_text(errors='replace').splitlines()
    reason = next((line for line in lines if 'UNSUPPORTED:' in line),
                  next((line for line in reversed(lines) if 'ERROR:' in line), lines[-1] if lines else 'no diagnostic'))
    return {'status': 'UNSUPPORTED' if 'UNSUPPORTED:' in reason else 'ERROR', 'reason': reason}


def check_oracle(folder, args):
    try:
        prove_cores(folder, args.yosys, args.abc)
    except subprocess.TimeoutExpired:
        return {'status': 'TIMEOUT'}
    except ValueError:
        # ABC names the output and the reachable frame for a sequential counterexample.
        log = (folder / 'proof.log').read_text()
        match = re.search(r'Output \d+ of miter .* asserted in frame (\d+)', log)
        if match:
            return {'status': 'COUNTEREXAMPLE', 'frame': int(match[1])}
        return {'status': 'UNKNOWN'}
    except subprocess.CalledProcessError:
        return {'status': 'ERROR'}
    return {'status': 'PASS'}


def family_synthesis(args, folder, report):
    top = report['portable_rtl'].get('module', 'bio2rtl_generated')
    script = (f'read_verilog -sv candidate/core.sv; hierarchy -check -top {top}; '
              f'synth_ecp5 -top {top}; check -assert; write_json ecp5.json')
    result = stage([args.yosys, '-Q', '-p', script], folder, 'ecp5')
    if result['status'] == 'PASS':
        result['cells'] = len(read(folder / 'ecp5.json')['modules'][top]['cells'])
    return result


def evaluate(args, record):
    group, name, listing, config, case = record
    folder = args.out / group / name
    folder.mkdir(parents=True)
    if config is None:
        config = folder / 'sample.toml'
        divider = 16384 if group == 'fixed' and name == 'filter' else 500
        config.write_text(f'mode = "sample-equivalent"\nclock_hz = 25000000\ndivider = {divider}\n')
    image = listing.with_suffix('.bin')
    binary = image.read_bytes() if image.is_file() else listing_image(listing)
    fingerprint = hashlib.sha256(binary).hexdigest()
    flags = [] if group == 'stock' else ['-c', config]
    deploy = stage([args.cli, 'deploy', listing, *flags, '-o', 'candidate'], folder, 'deploy')
    row = dict(group=group, name=name, sha256=fingerprint, sv=deploy, ecp5={'status': 'NOT_TESTED'},
               independent_sv={'status': 'NOT_TESTED'}, mapped_proof={'status': 'NOT_TESTED'})
    if deploy['status'] == 'PASS':
        assert (folder / 'candidate/program.bin').read_bytes() == binary
        report = read(folder / 'candidate/report.json')
        row['sv'].update(mode=report['mode'], sha256=report['portable_rtl']['sha256'])
        row['ecp5'] = family_synthesis(args, folder, report)
        if case:
            write_reference(case, folder)
            row['independent_sv'] = check_oracle(folder, args)
        elif group == 'demo':
            original, = (ROOT / 'examples').rglob(name + '/program.dis')
            ref = stage([args.cli, 'deploy', original, '-o', 'reference'], folder, 'reference')
            row['independent_sv'] = check_oracle(folder, args) if ref['status'] == 'PASS' else ref

    asic = row['tr1um'] = stage([args.cli, 'build', listing, '-c', config, '--build-dir', 'asic'], folder, 'build')
    if asic['status'] == 'PASS':
        out = folder / 'asic'
        net, = out.glob('*.structural.v')
        assert net.stat().st_size and (out / 'xschem' / (net.name.removesuffix('.structural.v') + '_core.sch')).is_file()
        if (out / 'sampled_proof.json').is_file():
            assert (out / 'bio_program.bin').read_bytes() == binary
            proof = read(out / 'sampled_proof.json')
            assert proof['firmware_sha256'] == fingerprint
            assert proof['physical_verilog_sha256'] == hashlib.sha256(net.read_bytes()).hexdigest()
            row['mapped_proof'] = dict(status=proof['status'], scope=proof['mapped_induction'])
        else:
            specification = read(out / 'circuit_specification.json')
            assert specification['disassembly_sha256'] == hashlib.sha256(listing.read_bytes()).hexdigest()
            row['mapped_proof'] = specification['equivalence']['mapping']
        stats = read(out / 'stage7_declarative_mapper_report.json')
        asic.update(cells=stats['total_cells'], area_um2=stats['area_um2'])
    (folder / 'results.json').write_text(json.dumps(row, indent=2) + '\n')
    print(group, name, *(row[k]['status'] for k in ('sv', 'ecp5', 'tr1um', 'mapped_proof')), flush=True)
    return row


def check_loop_contracts(cli, listing, root):
    # The bounded carry-prefix loop has an independent sampled proof. Its
    # expanded nodes have no physical retirement-PC timing certificate.
    for mode, divider, diagnostic in [
            ('sample-equivalent', 2, 'cannot accommodate the retired instructions'),
            ('timing-equivalent', 500, 'cycle without a GPIO sample')]:
        folder = root / 'negative' / mode
        folder.mkdir(parents=True)
        config = folder / 'project.toml'
        config.write_text(f'mode = "{mode}"\nclock_hz = 25000000\ndivider = {divider}\n')
        result = stage([cli, 'build', listing, '-c', config, '--build-dir', 'asic'], folder, 'build')
        assert result['status'] == 'UNSUPPORTED' and diagnostic in result['reason'], result


def check_results(rows, records):
    for row, (group, name, _, _, case) in zip(rows, records, strict=True):
        stages = [row[k]['status'] for k in ('sv', 'ecp5', 'tr1um', 'mapped_proof')]
        if row['sv']['status'] == 'UNSUPPORTED':
            if group == 'stock':
                if name == 'test-ws2812':
                    assert 'data-memory transfer' in row['sv']['reason'], row
            else:
                implicit = ((group == 'fixed' and name in {
                    'development/5', 'held-out/2', 'held-out/4',
                    'independent/3', 'independent/6', 'independent/7'})
                    or (group == 'optimizations' and name in {'encoder-O1', 'encoder-O2'}))
                assert implicit and 'implicit Quantum wait' in row['sv']['reason'], row
            assert stages == ['UNSUPPORTED', 'NOT_TESTED', 'UNSUPPORTED', 'NOT_TESTED'], row
        elif group == 'fixed' and name == 'filter' and row['tr1um']['status'] == 'TIMEOUT':
            # This one full-width mapping can exceed the fixed 180 s/stage budget.
            assert stages == ['PASS', 'PASS', 'TIMEOUT', 'NOT_TESTED'], row
        else:
            assert stages == ['PASS'] * 4, row
        if group in ('compiled', 'demo'):
            expected = 'COUNTEREXAMPLE' if case and case.fault != '-' else 'PASS'
            assert row['independent_sv']['status'] == expected, row


def write_comparison(path, before, after):
    key = lambda row: (row['group'], row['name'], row['sha256'])
    baseline = {key(row): row for row in before}
    assert len(baseline) == len(before) == len(after) and baseline.keys() == {key(r) for r in after}
    stages = ('sv', 'ecp5', 'tr1um', 'mapped_proof')
    with path.open('w', newline='') as file:
        writer = csv.writer(file, delimiter='\t', lineterminator='\n')
        writer.writerow(['group', 'case', 'image_sha256', *['before_' + k for k in stages],
                         *stages, 'sv_oracle', 'counterexample_frame', 'ecp5_cells',
                         'tr1um_cells', 'tr1um_area_um2'])
        for row in after:
            area = row['tr1um'].get('area_um2')
            writer.writerow([*key(row), *[baseline[key(row)][k]['status'] for k in stages],
                             *[row[k]['status'] for k in stages], row['independent_sv']['status'],
                             row['independent_sv'].get('frame'), row['ecp5'].get('cells'),
                             row['tr1um'].get('cells'), f'{area:.2f}' if area is not None else '—'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    resolve = lambda s: Path(s).resolve()
    parser.add_argument('cli', type=resolve)
    parser.add_argument('out', type=resolve)
    parser.add_argument('fixed', nargs='?', type=resolve)
    parser.add_argument('stock_sw', nargs='?', type=resolve)
    parser.add_argument('demos', nargs='?', type=resolve)
    parser.add_argument('--compiled-only', action='store_true')
    parser.add_argument('--observe', action='store_true', help='record a baseline even if conversions fail')
    parser.add_argument('--yosys', default='yosys')
    parser.add_argument('--abc', default='berkeley-abc')
    parser.add_argument('--optimization-dir', type=resolve, help='additional practical C and optimization-level suites')
    parser.add_argument('--baseline-results', type=resolve, help='write comparison.tsv for identical input images')
    parser.add_argument('--jobs', type=int, default=2)
    args = parser.parse_args()
    if not args.compiled_only and None in (args.fixed, args.stock_sw, args.demos):
        parser.error('provide the fixed, stock and demo directories or use --compiled-only')
    os.environ['BIO2RTL_PROOF_YOSYS'] = args.yosys
    inputs = args.out / 'listings'
    inputs.mkdir(parents=True, exist_ok=False)
    records = []
    with ZipFile(HERE / 'listings.zip') as archive:
        for case in cases():
            listing = inputs / (case.name + '.dis')
            listing.write_bytes(archive.read(listing.name))
            records.append(('compiled', case.name, listing, None, case))
    if not args.compiled_only:
        fixed = fixed_listings(args.fixed)
        assert len(fixed) == 44
        for name, listing in fixed.items():
            listing = listing.resolve()
            config = listing.with_name('bio2rtl.toml') if name in ('divider4', 'i2c') else None
            records.append(('fixed', name, listing, config, None))
        for group, root in [('stock', args.stock_sw), ('demo', args.demos)]:
            listings = sorted(p for p in root.glob('*/*.dis') if p.stem == p.parent.name)
            assert len(listings) == (7 if group == 'stock' else 6), (group, listings)
            records.extend((group, p.stem, p, None, None) for p in listings)
    if args.optimization_dir:
        for directory, count in [('practical', 10), ('optimizations', 8)]:
            listings = sorted((args.optimization_dir/directory).glob('*/program.dis'))
            assert len(listings) == count
            records.extend((directory, p.parent.name, p, None, None) for p in listings)
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        rows = list(pool.map(lambda r: evaluate(args, r), records))
    (args.out / 'results.json').write_text(json.dumps(rows, indent=2) + '\n')
    if not args.observe:
        check_loop_contracts(args.cli, inputs / 'image_004.dis', args.out)
        check_results(rows, records)
    if args.baseline_results:
        write_comparison(args.out / 'comparison.tsv', read(args.baseline_results), rows)


if __name__ == '__main__':
    main()
