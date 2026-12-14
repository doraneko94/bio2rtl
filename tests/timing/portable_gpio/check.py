"""Check the independently measured immediate-output contracts on both implementations."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[1] / "fixtures/stock-bio/blink.dis"


def family_cells(deploy, report, yosys):
    top = report['portable_rtl']['module']
    flags = (f'read_verilog -sv core.sv; hierarchy -check -top {top}; '
             f'synth_ecp5 -top {top}; check -assert; write_json ecp5.json')
    with (deploy/'synth.log').open('w') as log:
        subprocess.run([yosys,'-p',flags], cwd=deploy, stdout=log, check=True, timeout=120)
    return len(json.loads((deploy/'ecp5.json').read_bytes())['modules'][top]['cells'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('cli', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--invert',type=Path,help='unmodified bio-sim invert.dis for the cycle contract')
    parser.add_argument('--yosys', default='yosys')
    args = parser.parse_args()
    cli, out = args.cli.resolve(), args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    stock = SOURCE.read_text()
    alternate = stock.replace('00200537','00100537').replace('x10,0x200','x10,0x100')
    alternate = alternate.replace('4629','4615').replace('x12,10','x12,5')
    alternate = alternate.replace('46a9','468d').replace('x13,10','x13,3')
    rows = []
    for name, source, pin, high, low in (
            ('official', stock, 21, 144, 167), ('relocated', alternate, 20, 74, 48)):
        work = out / name
        work.mkdir()
        listing = work / 'input.dis'
        listing.write_text(source)
        config = (HERE/'clock.toml').read_text().replace('gpio=21', f'gpio={pin}')
        config = config.replace('= 311', f'= {high+low}').replace('= 144', f'= {high}')
        (work/'clock.toml').write_text(config)
        subprocess.run([cli,'deploy',listing,'-c','clock.toml','-o','deployment','--formal-yosys',args.yosys],cwd=work,check=True,timeout=120)
        deploy = work/'deployment'
        report = json.loads((deploy/'report.json').read_bytes())
        assert report['status'] == 'PASS' and report['hardware'] == 'NOT_TESTED'
        assert report['period_cycles'] == high+low and report['first_high_cycle'] == 58
        assert report['contract']['autonomous_pwm']['high_cycles'] == high
        assert report['portable_rtl']['sha256'] == hashlib.sha256((deploy/'core.sv').read_bytes()).hexdigest()
        assert report['verilog_sha256'] == hashlib.sha256((deploy/'tr1um/pulse_source.structural.v').read_bytes()).hexdigest()
        assert (deploy/'tr1um/xschem/pulse_source_core.sch').is_file()
        cells = family_cells(deploy, report, args.yosys)
        stats = json.loads((deploy/'tr1um/stage7_declarative_mapper_report.json').read_bytes())
        rows.append(dict(name=name, firmware=report['firmware_sha256'], pin=pin, high=high, low=low,
                         first_drive=report['first_drive_cycle'], first_high=report['first_high_cycle'],
                         official_cycles=report['golden_cycle_count'], repeat=report['golden_repeat_from_cycle'],
                         ecp5_cells=cells, tr1um_cells=stats['total_cells'], area_um2=stats['area_um2']))
    for name, cfg, diagnostic in [
            ('wrong-width', config.replace(f'high_cycles = {high}', f'high_cycles = {high-1}'), 'FAIL: PWM width'),
            ('wrong-gpio', config.replace(f'gpio={pin}', f'gpio={pin-1}'), 'machine-derived driven GPIO')]:
        path = work/(name+'.toml')
        path.write_text(cfg)
        res = subprocess.run([cli,'deploy',listing,'-c',path,'-o',work/name],capture_output=True,text=True,timeout=120)
        assert res.returncode and diagnostic in res.stderr and not (work/name/'core.sv').exists(), res.stderr
    if args.invert:
        deploy = out/'invert'
        subprocess.run([cli, 'deploy', args.invert.resolve(), '-c', HERE/'invert.toml', '-o', deploy,
                        '--formal-yosys', args.yosys], check=True, timeout=360)
        report = json.loads((deploy/'report.json').read_bytes())
        assert report['status'] == 'PASS' and report['mode'] == 'cycle-equivalent'
        assert report['hardware'] == 'NOT_TESTED' and report['input_gpio'] == 0 and report['output_gpio'] == 1
        assert report['portable_product']['transitions'] == report['mapped_product_transitions']
        assert report['portable_rtl']['sha256'] == hashlib.sha256((deploy/'core.sv').read_bytes()).hexdigest()
        stats = json.loads((deploy/'tr1um/stage7_declarative_mapper_report.json').read_bytes())
        rows.append(dict(name='invert', firmware=report['firmware_sha256'], official_states=report['reference_states'],
                         official_edges=report['reference_transitions'], portable_product=report['portable_product'],
                         ecp5_cells=family_cells(deploy, report, args.yosys), tr1um_cells=stats['total_cells'],
                         area_um2=stats['area_um2']))
    (out/'results.json').write_text(json.dumps(rows,indent=2)+'\n')


if __name__ == '__main__':
    main()
