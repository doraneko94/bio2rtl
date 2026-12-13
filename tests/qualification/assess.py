"""Run the existing comprehensive assessor on frozen images in this suite."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys
import model
import unseen

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'comprehensive'))
from assess import evaluate

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('cli','sim','out'):
        p.add_argument(key,type=lambda s:Path(s).resolve())
    p.add_argument('--jobs',type=int,default=2)
    p.add_argument('--seed',type=int,default=20261213)
    p.add_argument("--unseen",action="store_true")
    a=p.parse_args()
    suite=unseen if a.unseen else model
    with ThreadPoolExecutor(max_workers=a.jobs) as pool:
        list(pool.map(lambda name:evaluate(name,a,suite,HERE/'listings'),suite.PINS))
