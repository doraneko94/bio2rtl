"""Replay three reachable ordering counterexamples on sampled RTL generated from the unchanged listings."""
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'acceptance'))
from targets import compare_samples

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('work',type=Path)
    a=p.parse_args();result={}
    for name,stim,expected,broken,reason in [
            ('pulse_peak',[1,1,0],[0,0,2],[0,0,0],'clear before peak comparison'),
            ('interval_alarm',[0,0,4],[0,0,3],[0,0,2],'capture before increment'),
            ('dose_remaining',[0,0xc1],[0,10],[0,9],'decrement after priority load')]:
        d=a.work.resolve()/name;rtl=(d/'sampled-circuits.sv').resolve()
        assert rtl.is_file()
        for tag,values in [('original',expected),('reordered',broken)]:
            folder=d/tag;folder.mkdir(exist_ok=True)
            sim=compare_samples(folder,rtl,8,stim,values)
            assert sim['status']==('PASS' if tag=='original' else 'FAIL')
            if tag=='reordered':
                assert 'FATAL' in (folder/'compare.log').read_text()
        result[name]=dict(input=stim,staged=expected,mutant=broken,reason=reason,comparison='First different staged value observed at following sample.')
    (a.work/'ordering.json').write_text(json.dumps(result,indent=2)+'\n')

if __name__=='__main__': main()
