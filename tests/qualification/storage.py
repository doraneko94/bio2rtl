"""Map the same simplified word implementation before and after range refinement."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from boundaries import HERE
from assess import run
from records import physical, write

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("cli","work","out"):p.add_argument(key,type=lambda x:Path(x).resolve())
    a=p.parse_args()
    def one(name):
        old=(HERE.parent/"comprehensive/listings"/(name+".dis")).is_file()
        listing=(HERE.parent/"comprehensive" if old else HERE)/"listings"/(name+".dis")
        src=next(d/"sample.toml" for d in (a.work/k/name for k in ("old-base","base","first","old-final","final","hold-final")) if (d/"sample.toml").exists())
        dest=a.out/name
        dest.mkdir(parents=True)
        cfg=dest/"simplified.toml"
        cfg.write_text(src.read_text()+'word_implementation="simplified"\n')
        result=run(dest,"build",[a.cli,"build",listing,"-c",cfg,"--build-dir",dest/"asic"],120)
        write(dest/"result.json",dict(run=result,mapped=physical(dest/"asic")))
    names=["programmable_reload_timer","reload_timer_12bit","majority_history_7","reload_timer_6bit",
           "variable_limit_timer_10bit","rolling_population_9","rare_escape_counter","reload_timer_4bit_alt","rolling_population_6"]
    with ThreadPoolExecutor(2) as pool:list(pool.map(one,names))
