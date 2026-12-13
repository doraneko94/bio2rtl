"""Compare the two offline product screens and check the four frozen transfers."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from freeze import HERE, WIDTH
from targets import compare_samples

sys.path.insert(0, str(HERE.parent / 'circuits'))
from prove_architecture import prove


def summarize(report):
    products = {}
    for p in report['semiconductor_selection']['microcontrollers']:
        options = []
        for a in p['attempts']:
            if not (a.get('conditional') or a.get('design_candidate')):
                continue
            budget = a.get('budget') or a.get('partition_budget') or {}
            options.append(dict(method=a['method'], status='CONDITIONAL' if a.get('conditional') else 'DESIGN',
                                execution=a.get('execution'), cpu_cycles=budget.get('service_cycles',
                                    budget.get('estimated_period_cycles', a.get('cycles'))),
                                cpu_hz=budget.get('clock_hz', a.get('clock_hz')),
                                ram=budget.get('ram_reservation_bytes', budget.get('worker_ram_reservation_bytes', a.get('ram_reservation_bytes'))),
                                byte_cycles=(a.get('byte_service_estimate') or {}).get('body_cycles')))
        products[p['part']] = dict(status=p['status'], options=options)
    return products


def validate(report):
    selection = report['semiconductor_selection']
    req = selection['requirements']
    modes = {p['bit']: p for p in (req.get('directional_pads') or [])}
    if modes:
        assert set(modes) == set(req['input_pins']) | set(req['output_pins'])
        assert len(modes) == req['known_gpio_count'], 'shared input/output pad counted twice'
    for product in selection['microcontrollers']:
        profile = product.get('peripheral_specifications') or {}
        if product['status'] == 'INSUFFICIENT':
            assert product['preferred'] is None
        for route in product['attempts']:
            if modes and route.get('direction_register'):
                pins = route['pin_assignment']
                assert {p['bio'] for p in pins} == set(modes)
                assert len({p['pad'] for p in pins}) == len(pins) == len(modes)
                for p in pins:
                    assert p['mode'] == modes[p['bio']]['mode']
                    assert p['read'] == modes[p['bio']]['sample_physical_pad']
            cfg = route.get('resources', {})
            budget = route.get('budget') or {}
            if cfg.get('dreq') == 'DREQ_PIO0_RX0':
                assert cfg['from'] == 'PIO0.RXF0' and cfg['block'] == cfg['sm'] == 0
                assert cfg['instruction_words'] == 1 and cfg['dma_channel'] < profile['dma_channels']
                if route['design_candidate']:
                    assert budget['memory_fits'] and budget['service_cycles'] < route['configured_cpu_clocks_per_sample']
                    assert budget['service_cycles'] == budget['cpu_only_cycles'] - budget['removed_cycles'] + budget['added_cycles']
            if cfg.get('pwm'):
                pwm = cfg['pwm']
                assert len({pwm['timer'],cfg['timer'],cfg['sample_timer']}) == 3
                assert cfg['gpio'][pwm['pin'].split()[0]] == f"GPIO{pwm['BIO_output']}"
            if route.get('routing_complete_for_observed_pads'):
                pads=route['pin_assignment']
                assert set(map(int,pads)) == set(selection['requirements']['input_pins']) | set(selection['requirements']['output_pins'])
                assert len(set(pads.values())) == len(pads)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ['base', 'cli', 'yosys', 'work']:
        p.add_argument(arg, type=Path)
    p.add_argument('--fixed', type=Path, help='44 ordinary CLI reports from architectures.py')
    p.add_argument('--base-fixed', type=Path, help='Same 44 ordinary reports from the base CLI')
    args = p.parse_args()
    vectors = json.loads((HERE / 'vectors.json').read_text())
    files = {path.stem:path for path in (HERE / 'listings').glob('*.dis')}
    files.update({p.stem:p for p in (HERE.parent / 'acceptance/listings').glob('*.dis') if not p.stem.endswith('_reserve')})
    for group,names in [('sample-route',['travel','credit']),('control-mapping',['inventory','serial_panel'])]:
        files.update({name:HERE.parent/group/'listings'/f'{name}.dis' for name in names})
    files['counter_capture_8bit'] = Path('examples/counter_capture_8bit/program.dis')
    files['i2c'] = Path('examples/i2c_gpio_2bit/i2c-gpio-hw.dis')
    rows = {}
    for name,path in files.items():
        row = {}
        for side,cli in [('before',args.base),('after',args.cli)]:
            folder = (args.work/side/name).resolve()
            folder.mkdir(parents=True,exist_ok=True)
            opts = ['--emit-models'] if name in WIDTH and side=='after' else []
            subprocess.run(['/usr/bin/time','-f','%e %M','-o',folder.with_suffix('.time'),cli.resolve(),'spec',path,'-o',folder,*opts],check=True,stdout=subprocess.DEVNULL)
            r = json.loads((folder/'report.json').read_bytes())
            row[side] = summarize(r)
            elapsed,rss=folder.with_suffix('.time').read_text().split()
            row[side+'_profile']=dict(seconds=float(elapsed),peak_kib=int(rss))
            if side=='before':
                row['machine_sha256']=r['machine_sha256']
            else:
                assert row['machine_sha256']==r['machine_sha256']
                validate(r)
                if name in WIDTH:
                    rtl=next(folder.rglob('sampled-circuits.sv'))
                    row['finite_rtl']=compare_samples(folder,rtl,WIDTH[name],vectors['inputs'],vectors['expected'][name])['status']
                    row['initialized_transfer']=prove(folder,args.yosys.resolve(),functional=True)
                    assert row['finite_rtl']==row['initialized_transfer']=='PASS', row
        print(name, flush=True)
        rows[name]=row
    data={'programs':rows}
    if args.fixed:
        census={}
        for name in json.loads((args.fixed/'summary.json').read_text()):
            r=json.loads((args.fixed/name/'report.json').read_bytes())
            validate(r)
            census[name]=summarize(r)
            if args.base_fixed:
                before=json.loads((args.base_fixed/name/'report.json').read_bytes())
                assert all(r[key]==before[key] for key in ['machine_sha256','functions','architecture'])
                data.setdefault('fixed_before_status',{})[name]={p['part']:p['status'] for p in before['semiconductor_selection']['microcontrollers']}
        data['fixed']=census
    (args.work/'evaluation.json').write_text(json.dumps(data,indent=2)+'\n')


if __name__ == '__main__':
    main()
