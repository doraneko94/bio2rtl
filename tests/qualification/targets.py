"""Qualify a previously assessed image with the same FPGA, ASIC and timing drivers."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from functools import partial
import sys
from pathlib import Path
import model

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'comprehensive'))
from qualify import qualify
from shared import measure
from header_board import build
from assess import oracle

def targets(n,args):
    prior=(HERE.parent/'comprehensive/listings'/(n+'.dis')).is_file()
    listings=(HERE.parent/'comprehensive' if prior else HERE)/'listings'
    source=args.assessed/n
    is_filter=n.startswith(('dual_lane_nonlinear_filter','dual_rotate_filter'))
    if args.stage=='timing':
        return qualify(source,args,listings,shared=is_filter)
    if is_filter and args.stage=='shared':
        return measure(n,args.cli,source.parent.parent,args.out/n,
                       oracle if prior else model,listings,source.parent.name)
    if args.stage=='board' and (source/'portable-only/core.sv').is_file():
        return build(source/'portable-only',args.template,source/'spec/report.json',args.out/n/'board')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('stage',choices=['timing','shared','board'])
    for key in ('cli','sim','projection','assessed','out'):
        p.add_argument(key,type=lambda s:Path(s).resolve())
    p.add_argument('names',nargs='*')
    p.add_argument('--jobs',type=int,default=2)
    p.add_argument('--template',type=lambda s:Path(s).resolve())
    a=p.parse_args()
    with ThreadPoolExecutor(max_workers=a.jobs) as e:
        list(e.map(partial(targets,args=a),a.names or sorted(p.parent.name for p in a.assessed.glob('*/sample.toml'))))
