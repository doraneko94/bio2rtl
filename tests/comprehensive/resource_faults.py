"""Exercise real allocator output and the inclusive deadline of a generated shared schedule."""
import argparse
import copy
import json
from pathlib import Path
from assess import HERE, run
from collect import validate


def conflicts(report):
    validate(report)
    results = {}
    for mode in ('wrong_dma_source', 'missing_dma_channel'):
        bad = copy.deepcopy(report)
        product = next(p for p in bad['semiconductor_selection']['microcontrollers'] if p['part'] == 'RP2040')
        route = next(r for r in product['attempts'] if r.get('resources', {}).get('dreq') == 'DREQ_PIO0_RX0')
        cfg = route['resources']
        key = 'from' if mode == 'wrong_dma_source' else 'dma_channel'
        observed = cfg[key]
        cfg[key] = 'PIO1.RXF0' if key == 'from' else product['peripheral_specifications']['dma_channels']
        altered = cfg[key]
        try:
            validate(bad)
        except AssertionError:
            results[mode] = dict(status='DETECTED', part=product['part'], method=route['method'],
                                 original=observed, mutant=altered)
        else:
            raise AssertionError(mode)
    return results


def main(cli, work, out):
    out.mkdir(parents=True)
    read = lambda path: json.loads(path.read_bytes())
    results = conflicts(read(work/'ship/serial_limit_alarm/spec/report.json'))
    name = 'dual_lane_nonlinear_filter_long'
    project = work/'shared'/name
    schedule = read(project/'deployment/schedule.json')
    minimum = schedule['minimum_strobe_spacing']
    template = (project/'project.toml').read_text()
    for q in (minimum - 1, minimum):
        cfg = out/f'q{q}.toml'
        cfg.write_text(template.replace(str(schedule['project_period'] << 16), str(q << 16)))
        measured = run(out, f'deploy-{q}', [cli, 'deploy', HERE/'listings'/f'{name}.dis',
                       '-c', cfg, '-o', out/f'project-{q}', '--board', 'ulx3s-85'], 90)
        if q < minimum:
            assert measured['status'] == 'FAIL' and 'UNSUPPORTED' in str(measured), measured
        else:
            assert measured['status'] == 'PASS', measured
        results[str(q)] = measured
    (out/'results.json').write_text(json.dumps(results, indent=2)+'\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('cli','work','out'):
        parser.add_argument(arg, type=lambda s: Path(s).resolve())
    args = parser.parse_args()
    main(args.cli, args.work, args.out)
