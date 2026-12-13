"""Exercise semantic matching from changed machine images with the ordinary CLI."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
binary = Path(sys.argv[1]).resolve()
source = (here/'program.S').read_text()
# Separate dimensions: register allocation, counter width, edge polarity, clear.
variants = {
    'renamed': (source.replace('x8','x13').replace('x9','x14'), True, 8),
    'narrow': (source.replace('x8,x8,255','x8,x8,15')
               .replace('0x0d8f0000','0xf0000'), True, 4),
    'rising': (source.replace('and x11,x10,x6','and x11,x10,x5'), False, 0),
    'no_capture_clear': (source.replace('clear:\n    li x8,0\n    li x9,0',
                                        'clear:\n    li x8,0'), False, 0),
}
with tempfile.TemporaryDirectory() as tmp:
    for name,(text,want,width) in variants.items():
        case = Path(tmp)/name
        case.mkdir()
        (case/'program.S').write_text(text)
        shutil.copy(here/'build_bio.sh',case)
        subprocess.run([case/'build_bio.sh'],check=True)
        subprocess.run([binary,'spec',case/'program.dis','-o',case/'report'],check=True)
        r=json.loads((case/'report/report.json').read_text())
        designs=[c for c in r['allocation']['configurations'] if c.get('implementation') ==
                 'Edge-clocked counter with parallel capture']
        assert bool(designs) == want,name
        if want:
            assert {f['width'] for f in r['functions']['features'].values()} == {width}
        print(name, 'PASS')
