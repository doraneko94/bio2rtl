"""Write the project and independent finite witness inputs for a frozen image."""
import argparse
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path

here = Path(__file__).resolve().parent
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('listing', type=Path)
p.add_argument('out', type=Path)
p.add_argument('--period', type=int)
p.add_argument('--divider-restart', action='store_true')
a = p.parse_args()
src = a.listing.resolve()
suite = src.parent.parent
startup = here.parents[1] / 'timing/startup'
multiple = startup.parent / 'multiple_gpio'
if suite not in (here, here.parent / 'acceptance', startup, multiple):
    p.error('expected a frozen timing, acceptance or startup listing')
name = src.stem
if suite == multiple and src.parent.name == "feedback":
    vectors = json.loads(src.with_suffix(".json").read_text())
    width = 2
elif suite == multiple:
    frozen = json.loads((suite / "vectors.json").read_text())
    banks = frozen["programs"][name]["banks"]
    vectors = dict(input=frozen["inputs"], data=[d for d, _ in banks], oe=[e << 16 for _, e in banks])
    width = 1
elif suite == startup:
    vectors = json.loads(src.with_suffix('.json').read_text())
    width = 2 if name == 'turn_port' else 4
else:
    spec = spec_from_file_location('oracle', suite / 'reference.py')
    oracle = module_from_spec(spec)
    spec.loader.exec_module(oracle)
    width = oracle.WIDTH[name]
    n = len(oracle.stimulus()) if suite == here else 32
    vectors = dict(input=oracle.stimulus()[:n], data=list(oracle.outputs(name))[:n])
period = a.period if a.period is not None else (16384 if suite == here.parent / 'acceptance' else 512)
if not 2 <= period <= 65535:
    p.error('period must fit the integer Quantum divider')
restart = 'sampled_divider_restart=true\n' if a.divider_restart else ''
pins = ',\n'.join(f'{{name="PAD{i}",gpio={i}}}' for i in [*range(8), *range(16,16+width)])
a.out.mkdir(parents=True, exist_ok=True)
(a.out / 'project.toml').write_text(f'''schema="bio2rtl-project-v1.1"
name="{name}"
program="{src.name}"
io=[{pins}]
[clock]
mode="timing-equivalent"
source="time_ref"
[timing]
quantum_sampled=true
{restart}bio_clock_hz=25000000
quantum_divider_raw={period << 16}
gpio_sync_bypass_mask=0
tolerance_ps=0
''')
(a.out / 'vectors.json').write_text(json.dumps(vectors) + '\n')
