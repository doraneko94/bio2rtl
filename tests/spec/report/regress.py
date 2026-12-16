"""Compare selections and mappings to a separately built pre-redesign CLI."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from report_parity import check


def check_result(before,after):
    old=deepcopy(before)
    # Only a supplied logical width may change, and the physical candidates,
    # coverage, estimates, word-level circuits and startup evidence must stay exact.
    edges=after['functions']['connections']
    for a,b in zip(old['architecture']['overview']['connections'],after['architecture']['overview']['connections']):
        if a['width']!=b['width']:
            assert any(e['from']==b['from'] and e['to']==b['to'] and e.get('width')==b['width'] and e['role']==b['role'] for e in edges)
            a['width']=b['width']
    scope=after['allocation']['discrete_equivalence']
    assert scope in (old['allocation']['discrete_equivalence'],'')
    old['allocation']['discrete_equivalence']=scope
    for a,b in zip(old['semiconductor_selection']['specialist_ics'],after['semiconductor_selection']['specialist_ics']):
        if a.get('operating_conditions')!=b.get('operating_conditions'):
            assert b['operating_conditions']==after['allocation']['configurations'][b['configuration_index']]['conditions']
            a['operating_conditions']=b['operating_conditions']
    assert old==after, [k for k in old if old[k]!=after.get(k)]


def before_hardware_publication(value):
    """Reconstruct the expected 44 reports independently of the Rust renderer."""
    placeholders = {"physical_test", "physical_board_validation", "product_qualification", "hardware", "qualification",
                    "electrical", "electrical_qualification", "electrical_timing", "board"}
    if isinstance(value, list):
        return [before_hardware_publication(v) for v in value]
    if isinstance(value, dict):
        return {k: before_hardware_publication(v) for k, v in value.items()
                if not (k in placeholders and v in ("NOT_TESTED", "UNVERIFIED"))}
    if isinstance(value, str):
        return value.removesuffix(" Board timing and hardware NOT_TESTED.").replace(
            "All rates are models; board qualification is NOT_TESTED.", "All rates are model estimates.")
    return value


def check_non_mcu(before, after):
    for key in before.keys() | after.keys():
        if key not in ('allocation', 'implementation_models', 'placements', 'semiconductor_selection'):
            assert before.get(key) == after.get(key), key
    for key in before['semiconductor_selection'].keys() | after['semiconductor_selection'].keys():
        if key != 'microcontrollers':
            assert before['semiconductor_selection'].get(key) == after['semiconductor_selection'].get(key), key
    assert before['placements']['discrete'] == after['placements']['discrete']
    for placement in before['placements']['discrete']:
        index = placement['configuration']
        assert before['allocation']['configurations'][index] == after['allocation']['configurations'][index]


def fixed_listings(fixed):
    listings={str(p.parent.relative_to(fixed/'input')):p for p in (fixed/'input').glob('*/*/program.dis')}
    listings.update({
        'filter':fixed/'input/scale/filter/4096/program.dis',
        'window':fixed/'input/variants/window_falling.dis',
        'complementary':fixed/'input/practical/complementary/program.dis',
        'divider4':Path('examples/clock_divider_by4/clock_divider_by4.dis'),
        'i2c':Path('examples/i2c_gpio_2bit/i2c-gpio-hw.dis'),
        'parallel':Path('docs/chip-selection/parallel/parallel.dis'),
        'meter':Path('docs/chip-selection/meter/meter.dis'),
        'pwm':Path('docs/chip-selection/pwm/program.dis')})
    return {name:listings[name] for name in json.loads((fixed/'summary.json').read_bytes())}


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('baseline',type=Path)
    ap.add_argument('cli',type=Path)
    ap.add_argument('fixed',type=Path)
    ap.add_argument('out',type=Path)
    ap.add_argument("--identical", action="store_true",
                    help="Require byte-identical report.json and architecture.svg across a presentation-only change")
    ap.add_argument("--mcu-revision", action="store_true",
                    help="Check circuit semantics, all discrete placements and every non-MCU selection field across a speed-model revision")
    ap.add_argument("--hardware-records", action="store_true",
                    help="Require identical digital data, allowing only removal of obsolete hardware notes in the fixed corpus")
    args=ap.parse_args()
    listings=fixed_listings(args.fixed)
    results={}
    for case in listings:
        with tempfile.TemporaryDirectory(dir=args.out.parent) as td:
            old, new = Path(td)/"before", Path(td)/"after"
            for binary,dest in ((args.baseline,old),(args.cli,new)):
                subprocess.run([binary.resolve(),'spec',listings[case].resolve(),'-o',dest],env={'PATH':'','LANG':'C','HOME':td},
                               stdout=subprocess.DEVNULL,check=True)
            before=json.loads((old/'report.json').read_bytes())
            after=check(new)
            if args.identical:
                for artifact in ("report.json", "architecture.svg"):
                    assert (old/artifact).read_bytes() == (new/artifact).read_bytes(), (case,artifact)
            if args.hardware_records:
                assert before_hardware_publication(before) == after, case
                assert (old/'architecture.svg').read_bytes() == (new/'architecture.svg').read_bytes(), case
            elif args.mcu_revision:
                check_non_mcu(before,after)
                assert (old/'architecture.svg').read_bytes() == (new/'architecture.svg').read_bytes()
            else:
                check_result(before,after)
            products=after['semiconductor_selection']['microcontrollers']
            results[case]=dict(features=len(after['functions']['features']),
                               conditional_mcus=sum(m['status']=='CONDITIONAL' for m in products))
    assert len(results)==44
    args.out.write_text(json.dumps(results,indent=2)+'\n')


if __name__=='__main__':
    main()
