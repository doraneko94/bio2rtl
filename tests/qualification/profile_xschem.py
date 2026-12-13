"""Time actual Xschem operations on the complete cell view, then verify its hierarchical SPICE."""
import argparse
import json
import os
import subprocess
import time
from pathlib import Path
from boundaries import HERE
from assess import run, ROOT

PROFILE = """
proc measured {name action} {
    set start [clock milliseconds]
    uplevel 1 $action
    set file [open $::env(BIO_QUAL_TIMES) a]
    chan puts $file "$name [expr {[clock milliseconds] - $start}]"
    close $file
}
if {[catch {
    measured load {xschem load -nodraw $env(BIO_QUAL_SHEET)}
    measured connectivity {set nodes [xschem list_nets]}
    measured top_spice {xschem netlist -nohier $env(BIO_QUAL_TOP)}
    measured hierarchical_spice {xschem netlist $env(BIO_QUAL_FULL)}
} reason]} {
    puts stderr $reason
    exit 1
}
exit 0
"""

def measure(mapped, routed, out):
    xs = routed / 'build/xschem'
    name = next(xs.glob('*_core.sch')).stem
    out.mkdir(parents=True)
    full = out / 'hierarchy.spice'
    env = dict(os.environ, BIO_QUAL_SHEET=str(xs / 'labelled' / (name + '.sch')),
               BIO_QUAL_TIMES=str(out/'stages.tsv'), BIO_QUAL_TOP=str(out/'top.spice'), BIO_QUAL_FULL=str(full))
    started = time.monotonic()
    proc = subprocess.run(['xschem','-q','-x','--rcfile','xschemrc.bio2rtl','-o',out,
                           '--command',PROFILE], cwd=xs, env=env, capture_output=True,
                          timeout=90, text=True)
    elapsed = time.monotonic() - started
    (out/'xschem.log').write_text(proc.stdout + proc.stderr)
    timings = out/'stages.tsv'
    stages = {name:int(ms) for name,ms in (line.split() for line in timings.read_text().splitlines())} if timings.is_file() else {}
    if proc.returncode or len(stages)!=4 or not full.is_file():
        raise ValueError(f"Xschem profile incomplete: {out/'xschem.log'}")
    verdict = run(out,'compare',['python3',ROOT/'tests/practical/xschem.py',
                  mapped/'spice'/(name+'.spice'),full],90)
    result = dict(milliseconds=stages, process_seconds=round(elapsed,3),
                  compare=verdict, interface=json.loads((out/'compare.log').read_text())
                  if verdict['status']=='PASS' else None)
    (out/'result.json').write_text(json.dumps(result, indent=2)+'\n')
    if verdict['status']!='PASS':
        raise ValueError('Hierarchical re-export mismatch')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('mapped','routed','out'):
        p.add_argument(key,type=lambda s:Path(s).resolve())
    measure(**vars(p.parse_args()))
