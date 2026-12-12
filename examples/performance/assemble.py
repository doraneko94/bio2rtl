"""Assemble both implementations and apply the pinned official linked errata checks."""
from hashlib import sha256
import json
from pathlib import Path
import sys
from reference import CASES

here = Path(__file__).resolve().parent
sys.path.insert(0,str(here.parents[1]/'tests/spec/selection'))
from quantum import assemble, repair, module
sw = Path(sys.argv[1]).resolve()/'sw'
sys.path.insert(0,str(sw))
from bio_errata_check import scan_linked_code
fix = module("patcher", sw/"clang2rustasm.py")
for name in (*CASES, 'fixtures/usb_integrator'):
    record={}
    for source in sorted((here/name).glob('*.S')):
        style=source.stem
        work=Path(sys.argv[2]).resolve()/name/style
        work.mkdir(parents=True,exist_ok=True)
        code=assemble(work,source.read_text())
        issues=scan_linked_code(code,len(code))
        if issues: code=repair(work,work/'code.bin',issues,fix)
        remaining=scan_linked_code(code,len(code))
        if remaining: raise ValueError(remaining)
        source.with_suffix('.dis').write_bytes((work/'program.dis').read_bytes())
        source.with_suffix('.bin').write_bytes(code)
        record[style]=dict(bytes=len(code),sha256=sha256(code).hexdigest(),repaired=len(issues),linked_errors=remaining)
    (here/name/'errata.json').write_text(json.dumps({key:record[key] for key in ('program','alternative') if key in record},indent=2)+'\n')
