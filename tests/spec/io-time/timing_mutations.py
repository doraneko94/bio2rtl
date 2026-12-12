"""Run the *same* time-domain induction against a mutated emitted circuit."""
import argparse
from pathlib import Path
import subprocess


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('deployment',type=Path)
    p.add_argument('yosys')
    p.add_argument('out',type=Path)
    p.add_argument('--peak-order',action='store_true',help='mutate the frozen pulse_peak capture to read the timer after clear')
    a=p.parse_args()
    positive=a.deployment/'timing'
    rtl=(positive/'target.v').read_text()
    changes={
        'period':('phase+1\'b1','phase+2\'d2'),
        'short_pulse_aperture':('sync2<=sync1','sync2<=gpio_sample'),
        'publish':('if(tick) begin published<=','if(!tick) begin published<='),
        'oe':('assign oe=reset ?', 'assign oe=(reset || tick) ?'),
    }
    if 'published_oe<=pad_oe' in rtl:
        changes['next_direction_one_sample_early']=('published_oe<=pad_oe','published_oe<=sampled_next_pad_oe')
    if a.peak_order:
        # In this fixed negative fixture n10 is the old timer, n0 its cleared
        # value and n30 the branch that writes a new peak before clearing it.
        changes={'clear_before_save':('n30 ? n10 : n11','n30 ? n0 : n11')}
    for name,(pattern,edit) in changes.items():
        assert rtl.count(pattern)==1
        d=a.out/name;d.mkdir(parents=True,exist_ok=True)
        (d/'target.v').write_text(rtl.replace(pattern,edit))
        (d/'pin_reference.v').write_bytes((positive/'pin_reference.v').read_bytes())
        with (d/'result.log').open('w') as log:
            proc=subprocess.run([a.yosys,'-Q','-s',(positive/'pins.ys').resolve()],cwd=d,stdout=log,stderr=log)
        assert proc.returncode!=0 and 'proof did fail' in (d/'result.log').read_text(),name
        print(name,'counterexample')
if __name__=='__main__': main()
