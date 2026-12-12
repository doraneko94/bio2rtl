"""Write the project and independent finite witness inputs for a frozen image."""
import argparse
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path

here = Path(__file__).resolve().parent
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('listing', type=Path)
p.add_argument('out', type=Path)
a = p.parse_args()
src = a.listing.resolve()
suite = src.parent.parent
if suite not in (here, here.parent / 'acceptance'):
    p.error('expected one of the two frozen suites')
spec = spec_from_file_location('oracle', suite / 'reference.py')
oracle = module_from_spec(spec)
spec.loader.exec_module(oracle)
name = src.stem
width = oracle.WIDTH[name]
period = 512 if suite == here else 16384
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
bio_clock_hz=25000000
quantum_divider_raw={period << 16}
gpio_sync_bypass_mask=0
tolerance_ps=0
''')
n = len(oracle.stimulus()) if suite == here else 32
vectors = dict(input=oracle.stimulus()[:n], data=list(oracle.outputs(name))[:n])
(a.out / 'vectors.json').write_text(json.dumps(vectors) + '\n')
