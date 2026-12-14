"""Rebuild old/current offline reports and price complete linked services. Run at repo root."""
import argparse
import hashlib
import json
from pathlib import Path
import re
from statistics import median
import subprocess
import tarfile
from tempfile import TemporaryDirectory


def read(path):
    return json.loads(path.read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def worker_opcodes(listing):
    body = listing.split('<bio_service_work>:', 1)[1].split('\n\n', 1)[0]
    return [m.group(1) for m in re.finditer(r'^\s*[0-9a-f]+:\s+(\S+)', body, re.M)]


def offline(report, part):
    for config in report['allocation']['configurations']:
        model = config.get('internal_cpu_model') or {}
        if part in config['devices'] and model.get('estimated_period_cycles'):
            return {k: model.get(k) for k in ('clock_hz', 'estimated_period_cycles',
                    'maximum_estimated_sampling_hz', 'cycles', 'conservative',
                    'worker_memory_fits', 'clock_comparison')}
    return None


def screen(model, decision, hz):
    if decision['status'] == 'INSUFFICIENT':
        return 'RESOURCE_SHORTAGE'
    if not model or not model['worker_memory_fits']:
        return 'UNRATED'
    clock = model['clock_hz']
    if clock < hz:
        return 'INSUFFICIENT_AT_THIS_CLOCK'
    if hz * model['estimated_period_cycles'] > clock:
        return 'ABOVE_MODELED_BUDGET'
    conservative = model.get('conservative')
    if conservative and hz * conservative['estimated_period_cycles'] > clock:
        return 'VERIFY_REGISTER_SCHEDULE'
    return 'WITHIN_ESTIMATE'


def grid(report, part, hz):
    alloc = report['allocation']
    exact = []
    for item in alloc['frequency_selection']['settings']:
        choice = alloc['prototype_choices'][item['choice']]
        if part not in choice['devices'] or choice['performance']['evidence'] != 'OPERATION_ESTIMATE':
            continue
        clock, (first, last), (lo, hi) = item['numerator'], item['divider'], item['counts_or_fitted_ohms']
        for d in range(first, last+1):
            n, remainder = divmod(clock, d*hz)
            if not remainder and lo <= n <= hi:
                exact.append([d, n])
                break
    return exact[0] if exact else None


def source_rates(binaries, listing, expected_digest):
    # The host contracts are synthetic and bind the actual CLI selector on identical machine code.
    matrix = {}
    with TemporaryDirectory() as td:
        work = Path(td)
        program = work/'input.dis'
        program.write_bytes(listing.read_bytes())
        rates = (10000,50000,80000,100000,100003,120000,150000,200000,500000,1000000,200000000)
        for hz in rates:
            (work/'bio2rtl.toml').write_text(f'mode="timing-equivalent"\nclock_hz={4*hz}\ndivider=4\n')
            row = {}
            for stage, cli in binaries.items():
                dest = work/f'{stage}-{hz}'
                subprocess.run([cli,'spec',program,'-o',dest],check=True,stdout=subprocess.DEVNULL)
                report = read(dest/'report.json')
                assert report['machine_sha256'] == expected_digest
                row[stage] = {d['part']:d['status'] for d in report['semiconductor_selection']['microcontrollers']}
                if stage == 'after':
                    for product in ('RP2040', 'RP2350A'):
                        m = next(d for d in report['semiconductor_selection']['microcontrollers'] if d['part']==product)
                        screens = {a.get('service_screen',{}).get('status') for a in m['attempts']}
                        if hz == 100000:
                            assert 'MEETS_ESTIMATE' in screens and m['status']=='CONDITIONAL'
                        if hz == 100003:
                            assert 'MEETS_ESTIMATE' in screens and m['status']!='CONDITIONAL'
                        if hz == 200000000:
                            assert 'INSUFFICIENT_FOR_THIS_CPU_SERVICE' in screens
            matrix[hz] = row
    return matrix


def evaluate(args):
    base = Path('docs/chip-selection')
    cases = dict(counter=Path('examples/counter_capture_8bit/program.dis'),
                 pdm=Path('examples/serial_pdm_8bit/program.dis'),
                 divider=Path('examples/clock_divider_by4/clock_divider_by4.dis'),
                 i2c=Path('examples/i2c_gpio_2bit/i2c-gpio-hw.dis'),
                 meter=base/'meter/meter.dis', pwm=base/'pwm/program.dis',
                 parallel=base/'parallel/parallel.dis', filter=args.fixed/'input/scale/filter/4096/program.dis',
                 wide=Path('tests/comprehensive/listings/wide_signed_accumulator.dis'))
    cases.update((n, args.wide/n/'program.dis') for n in ('count32','count64'))
    refs = read(Path('docs/baseline/bio2spec-cross-chip.json'))['programs']
    evidence = {}
    with tarfile.open('docs/baseline/bio2spec-production-evidence.tar.xz') as archive:
        for name, source in dict(hold6='independent/1/program.dis', serial='development/8/program.dis',
                                 hold='development/2/program.dis', pulse='variants/trigger_pulse.dis',
                                 tally='held-out/5/program.dis', vote='development/1/program.dis').items():
            listing = args.out/'input'/name/'program.dis'
            listing.parent.mkdir(parents=True, exist_ok=True)
            listing.write_bytes(archive.extractfile('inputs/'+source).read())
            cases[name] = listing
    with tarfile.open('docs/baseline/bio2spec-cross-chip-evidence.tar.xz') as archive:
        for name in refs:
            for board in ('pico','pico2'):
                listing = f'reports/{name}/service-{board}/service.dis'
                evidence[name, board] = worker_opcodes(archive.extractfile(listing).read().decode())
    errors = {'register': [], 'spill': [], 'previous_at_same_clock': []}
    result = {}
    for name, listing in cases.items():
        reports = {}
        for tag, cli, options in [('before', args.baseline, []), ('offline', args.cli, []),
                                  ('linked', args.cli, ['--cpu-paths','--pico-service','--port-packs',str(args.packs.resolve())])]:
            out = args.out/tag/name
            subprocess.run([cli, 'spec', listing, '-o', out, *options], check=True)
            reports[tag] = read(out/'report.json')
        old, normal, linked = (reports[k] for k in ('before','offline','linked'))
        digest = normal['machine_sha256']
        assert all(r['machine_sha256']==digest and r['clock']==normal['clock'] for r in reports.values())
        rows = {}
        for device in normal['semiconductor_selection']['microcontrollers']:
            part = device['part']
            previous = next(d for d in old['semiconductor_selection']['microcontrollers'] if d['part']==part)
            prior = offline(old, part)
            model = offline(normal, part)
            record = dict(previous=prior, register_schedule=model, status=device['status'],
                          methods=sorted({a['method'] for a in device['attempts']}),
                          reason=device['reason'])
            rows[part] = record
            conditional = None
            for service in linked['allocation'].get('linked_services', []):
                if part not in service['devices']:
                    continue
                path = args.out/'linked'/name
                board = service['board']
                elf_hash = sha(path/service['elf']['path'])
                assert elf_hash == service['elf']['sha256']
                analysis = service['path_analysis']
                record['elf_sha256'] = elf_hash
                record['compiled_status'] = analysis.get('model_class') or analysis
                conditional = analysis.get('conditional')
                if name in refs:
                    assert digest == refs[name]['machine_sha256']
                    ref = next(s for s in refs[name]['linked_images'] if s['board']==board)
                    assert evidence[name,board]
                    record['archived_120MHz'] = dict(elf_sha256=ref['elf_sha256'],
                        cycles=ref['timing']['minimum_period_clocks'],
                        same_worker_mnemonics=evidence[name,board]==worker_opcodes((path/f'service-{board}/service.dis').read_text()))
            for config in linked['allocation']['configurations']:
                port = config.get('linked_port')
                if part in config['devices'] and port:
                    conditional = port.get('conditional')
                    record['elf_sha256'] = port['elf_sha256']
                    assert sha(args.out/'linked'/name/port['elf']) == port['elf_sha256']
            if conditional:
                cycles = conditional['minimum_period_clocks']
                record['linked'] = {k: conditional.get(k) for k in ('work_cycles_upper','dispatch_cycles',
                              'poll_miss_cycles','minimum_period_clocks','maximum_estimated_sampling_hz','conditions')}
                if model and model['worker_memory_fits']:
                    assert model['clock_hz']//cycles == conditional['maximum_estimated_sampling_hz']
                    for key, estimate in [('register', model), ('spill', model['conservative']), ('previous_at_same_clock', prior)]:
                        if not estimate:
                            continue
                        error = 100*(cycles/estimate['estimated_period_cycles']-1)
                        record[key+'_rate_error_percent'] = round(error, 3)
                        errors[key].append(error)
            if name in ('counter','pdm'):
                points = {10000,50000,80000,100000,120000,150000,200000,500000,1000000}
                for est in [prior, model, (model or {}).get('conservative')]:
                    if est:
                        limit = est['maximum_estimated_sampling_hz']
                        points.update([limit-1,limit,limit+1])
                record['requested_samples_per_second'] = {rate:dict(
                    old_cpu=screen(prior,previous,rate), old_feasible_timer_div_count=grid(old,part,rate),
                    new_cpu=screen(model,device,rate), new_feasible_timer_div_count=grid(normal,part,rate),
                    linked_cpu_fits=(cycles*rate <= model['clock_hz']) if conditional and model else None)
                    for rate in sorted(points)}
        result[name] = dict(machine_sha256=digest, devices=rows)
        if name in ('counter','pdm'):
            result[name]['configured_selection'] = source_rates({'before':args.baseline, 'after':args.cli},listing,digest)
    def stats(items):
        absolute = list(map(abs, items))
        return dict(count=len(items), median_absolute_percent=round(median(absolute),3),
                    maximum_absolute_percent=round(max(absolute),3), over=sum(e>0 for e in items),
                    under=sum(e<0 for e in items), equal=items.count(0))
    return dict(baseline='05f455abd19ca0c42f5294b55595e08a3ff02f5a', hardware='NOT_TESTED',
                error_basis='100 * (conditional offline rate / linked full-service rate - 1), before integer rounding, at the same target clock.',
                statistics={k:stats(v) for k,v in errors.items()}, cases=result)


if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    for arg in ('baseline','cli','fixed','wide','packs','out','result'):
        ap.add_argument(arg, type=Path)
    args = ap.parse_args()
    args.result.parent.mkdir(parents=True,exist_ok=True)
    args.result.write_text(json.dumps(evaluate(args),indent=2)+'\n')
