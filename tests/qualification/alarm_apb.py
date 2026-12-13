"""Cover every threshold/value pair on the official model at the frozen divider."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import model
import unseen
from boundaries import HERE
from assess import official

def sweep(name, suite, sim, out):
    words=list(suite.samples(name))
    rows=list(suite.evaluate(name,words))
    # 16 shift samples, LATCH + simultaneous SAMPLE, then all 256 value pairs.
    stride=16+2+512
    assert len(rows)==256*stride+96
    def batch(first):
        begin,end=first*stride,(first+8)*stride
        # Initialize with the preceding whole serial transfer and its final
        # sample, so the old committed threshold at the next LATCH is known.
        start=max(0,begin-stride)
        tail=96 if first==248 else 0
        local=list(suite.evaluate(name,words[start:end+tail]))
        assert local[begin-start:]==rows[begin:end+tail]
        folder=out/name/str(first)
        folder.mkdir(parents=True)
        result=official(folder,HERE/"listings"/(name+".bin"),local,512,sim,256)
        return dict(result,first=first,last=first+7,pairs=2048)
    with ThreadPoolExecutor(2) as pool:
        records=list(pool.map(batch,range(0,256,8)))
    (out/name/"results.json").write_text(json.dumps(records,indent=2)+"\n")
    print(name,sum(r["pairs"] for r in records if r["status"]=="PASS"),flush=True)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("sim",type=lambda s:Path(s).resolve())
    p.add_argument("out",type=lambda s:Path(s).resolve())
    a=p.parse_args()
    for n,s in [("serial_threshold_ge_8bit",model),("serial_compare_reverse",unseen)]:
        sweep(n,s,a.sim,a.out)
