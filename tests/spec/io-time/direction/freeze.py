"""Build the supplementary drive/release fixture, independent of the four blind cases."""
from pathlib import Path
import json
import sys

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parents[1]/'acceptance'))
from build import build_images

upstream, out = map(Path,sys.argv[1:])
samples = [0,2,3,1,0,1,3,2]*4
values = [(pad & 2) << 1 for pad in samples]
build_images(here, upstream, out, ['direction'], samples, lambda _: values)
(out/'vectors.json').write_text(json.dumps(dict(input=samples,data=values,oe=[3<<18 if p&1 else 0 for p in samples]))+'\n')
