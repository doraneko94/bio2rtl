"""Check final compiler outputs against the actual circuits used by both seeds and technology tools."""
import argparse
from pathlib import Path
from records import classify_report, OLD, model, unseen, read, write
from assess import ROOT, run
from collect import sha, validate

def compare(cli,work,out):
    checked={}
    for n in [*OLD,*model.PINS,*unseen.PINS]:
        d=out/n
        d.mkdir(parents=True)
        source=next(s for s in [work/"release"/n,work/"ship"/n] if (s/"spec/report.json").is_file())
        group="comprehensive" if n in OLD else "qualification"
        listing=ROOT/"tests"/group/"listings"/(n+".dis")
        cfg=next(f for f in [work/g/n/"sample.toml" for g in ("old-final","final","hold-final")] if f.is_file())
        assert run(d,"spec",[cli,"spec",listing,"--emit-models","-o",d/"spec"],120)["status"]=="PASS",n
        current=read(d/"spec/report.json"); prior=read(source/"spec/report.json")
        validate(current)
        assert current["machine_sha256"]==prior["machine_sha256"]==sha(listing.with_suffix(".bin"))
        assert classify_report(current)==classify_report(prior),n
        assert current["functions"]["evidence"]["word_transfer"]==prior["functions"]["evidence"]["word_transfer"],n
        assert run(d,"deploy",[cli,"deploy",listing,"-c",cfg,"-o",d/"portable"],120)["status"]=="PASS",n
        core=next(p/"core.sv" for p in [source/"portable",source/"standalone"] if (p/"core.sv").is_file())
        assert sha(core)==sha(d/"portable/core.sv"),n
        checked[n]=dict(status="PASS",machine=sha(listing.with_suffix(".bin")),sample_rtl=sha(core))
        write(out/"checked.json",checked)
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("cli","work","out"):p.add_argument(key,type=lambda s:Path(s).resolve())
    compare(**vars(p.parse_args()))
